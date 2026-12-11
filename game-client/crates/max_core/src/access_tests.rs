use super::*;
use crate::enums::unit_flags::{
    ELECTRONIC_UNIT, GROUND_COVER, MOBILE_LAND_UNIT, MOBILE_SEA_UNIT, SELECTABLE,
};
use crate::enums::{Surface, TeamClan};
use crate::team::TeamKind;

fn state() -> GameState {
    let mut state = GameState::new();
    state.teams[0].team_type = TeamKind::Player;
    state.teams[1].team_type = TeamKind::Player;
    state.team_units[0] = crate::team::TeamUnits::with_clan(TeamClan::Random);
    state.team_units[1] = crate::team::TeamUnits::with_clan(TeamClan::Random);
    state
}

fn spawn(
    state: &mut GameState,
    unit_type: UnitType,
    team: TeamId,
    grid: Point,
    flags: u32,
) -> UnitId {
    state
        .spawn_unit(unit_type, team, grid, flags)
        .expect("spawn")
}

#[test]
fn unit_type_table_matches_resource_units() {
    assert_eq!(UNIT_TYPE_PROPERTIES.len(), 93);
    assert_eq!(unit_type_flags(UnitType::GoldRefinery), 0x0160_4210);
    assert_eq!(
        unit_type_land_type(UnitType::GoldRefinery),
        SURFACE_TYPE_LAND
    );
    assert_eq!(unit_type_land_type(UnitType::Fighter), SURFACE_TYPE_ALL);
    assert_eq!(unit_type_land_type(UnitType::ArmouredPersonnelCarrier), 0x7);
    assert_eq!(
        unit_type_flags(UnitType::Tank) & MOBILE_LAND_UNIT,
        MOBILE_LAND_UNIT
    );
    assert_eq!(
        unit_type_flags(UnitType::GoldRefinery) & ELECTRONIC_UNIT,
        ELECTRONIC_UNIT
    );
    assert_eq!(
        unit_type_flags(UnitType::Rocket) & crate::enums::unit_flags::MISSILE_UNIT,
        crate::enums::unit_flags::MISSILE_UNIT
    );
}

#[test]
fn surface_rules_follow_land_type() {
    let mut state = state();
    let same = ACCESS_MODIFIER_SAME_CLASS_BLOCKS;

    // Land: a ground unit passes.
    assert_eq!(
        is_accessible(&state, UnitType::Tank, TeamId::RED, Point::new(5, 5), same),
        4
    );

    // Water: a tank — no, the surveyor (LAND|WATER|COAST) — yes.
    state.map.surface.set(6, 5, Surface::WATER);
    assert_eq!(
        is_accessible(&state, UnitType::Tank, TeamId::RED, Point::new(6, 5), same),
        0
    );
    assert_eq!(
        is_accessible(
            &state,
            UnitType::Surveyor,
            TeamId::RED,
            Point::new(6, 5),
            same
        ),
        4
    );
    // An air unit (land_type = ALL) passes over water.
    assert_eq!(
        is_accessible(
            &state,
            UnitType::Fighter,
            TeamId::RED,
            Point::new(6, 5),
            same
        ),
        4
    );
    // A ship on land — no, the CLNTRANS amphibian (0x7) — yes.
    assert_eq!(
        is_accessible(
            &state,
            UnitType::Corvette,
            TeamId::RED,
            Point::new(5, 6),
            same
        ),
        0
    );
    assert_eq!(
        is_accessible(
            &state,
            UnitType::ArmouredPersonnelCarrier,
            TeamId::RED,
            Point::new(5, 6),
            same
        ),
        4
    );

    // Off the map — 0.
    assert_eq!(
        is_accessible(&state, UnitType::Tank, TeamId::RED, Point::new(-1, 0), same),
        0
    );
    assert_eq!(
        is_accessible(
            &state,
            UnitType::Tank,
            TeamId::RED,
            Point::new(112, 0),
            same
        ),
        0
    );
}

#[test]
fn stationary_units_change_cost_and_block() {
    let mut state = state();
    let same = ACCESS_MODIFIER_SAME_CLASS_BLOCKS;

    // Slab: driving over it is cheaper (2).
    spawn(
        &mut state,
        UnitType::SmallSlab,
        TeamId::RED,
        Point::new(7, 5),
        STATIONARY | GROUND_COVER,
    );
    assert_eq!(
        is_accessible(&state, UnitType::Tank, TeamId::RED, Point::new(7, 5), same),
        2
    );
    // Road: cheaper for wheeled movement, a second road is not allowed.
    spawn(
        &mut state,
        UnitType::Road,
        TeamId::RED,
        Point::new(8, 5),
        STATIONARY | GROUND_COVER,
    );
    assert_eq!(
        is_accessible(&state, UnitType::Tank, TeamId::RED, Point::new(8, 5), same),
        2
    );
    assert_eq!(
        is_accessible(&state, UnitType::Road, TeamId::RED, Point::new(8, 5), same),
        0
    );

    // A detected enemy mine blocks the cell.
    let mine = spawn(
        &mut state,
        UnitType::LandMine,
        TeamId::GREEN,
        Point::new(9, 5),
        crate::enums::unit_flags::GROUND_COVER | STATIONARY,
    );
    {
        let unit = state.unit_mut(mine).unwrap();
        unit.spot_by_team(TeamId::RED);
    }
    assert_eq!(
        is_accessible(&state, UnitType::Tank, TeamId::RED, Point::new(9, 5), same),
        0
    );
    // An own mine does not block.
    assert_ne!(
        is_accessible(
            &state,
            UnitType::Tank,
            TeamId::GREEN,
            Point::new(9, 5),
            same
        ),
        0
    );
}

#[test]
fn bridge_and_platform_modify_surface() {
    let mut state = state();
    let same = ACCESS_MODIFIER_SAME_CLASS_BLOCKS;
    state.map.surface.set(10, 5, Surface::WATER);
    spawn(
        &mut state,
        UnitType::Bridge,
        TeamId::RED,
        Point::new(10, 5),
        STATIONARY | GROUND_COVER,
    );

    // Ground: across the bridge (2), the surface is land.
    assert_eq!(
        is_accessible(&state, UnitType::Tank, TeamId::RED, Point::new(10, 5), same),
        2
    );
    assert_eq!(
        modified_surface_type(&state, Point::new(10, 5), false),
        SURFACE_TYPE_LAND
    );
    // Naval: the bridge is water, cost 4.
    assert_eq!(
        is_accessible(
            &state,
            UnitType::Corvette,
            TeamId::RED,
            Point::new(10, 5),
            same
        ),
        4
    );
    assert_eq!(
        modified_surface_type(&state, Point::new(10, 5), true),
        SURFACE_TYPE_WATER
    );

    // `Access_GetBridge` (`access.cpp:1533`): the bridge on the cell; a naval
    // unit released there raises it (`units_manager.cpp:3891-3897`).
    let bridge = get_bridge(&state, Point::new(10, 5)).expect("bridge on the cell");
    assert_eq!(
        state.unit(bridge).map(|unit| unit.unit_type),
        Some(UnitType::Bridge)
    );
    assert_eq!(get_bridge(&state, Point::new(5, 5)), None);
    assert_eq!(get_bridge(&state, Point::new(-1, 0)), None);
}

#[test]
fn pins_and_infiltrator_make_unit_engaged() {
    let mut state = state();
    let tank = spawn(
        &mut state,
        UnitType::Tank,
        TeamId::RED,
        Point::new(5, 5),
        MOBILE_LAND_UNIT | SELECTABLE,
    );
    let mut unit = state.unit(tank).unwrap().clone();
    assert!(!is_engaged(&state, &unit));

    unit.pin_count = 1;
    assert!(is_engaged(&state, &unit));
    assert!(are_there_pins(&unit));

    unit.pin_count = 0;
    unit.orders = UnitOrder::Await;
    state.write_unit(tank, unit);

    // A saboteur "holding" the target blocks it too.
    let commando = spawn(
        &mut state,
        UnitType::Infiltrator,
        TeamId::GREEN,
        Point::new(5, 6),
        MOBILE_LAND_UNIT | SELECTABLE,
    );
    {
        let unit = state.unit_mut(commando).unwrap();
        unit.parent_unit = Some(tank);
        unit.orders = UnitOrder::AwaitStealUnit;
        unit.state = UnitOrderState::InProgress;
    }
    let tank_unit = state.unit(tank).unwrap().clone();
    assert!(is_engaged(&state, &tank_unit));
    assert!(is_engaged_by_infiltrator(&state, &tank_unit));
}

#[test]
fn receiver_unit_accepts_commando() {
    let mut state = state();
    let barracks = spawn(
        &mut state,
        UnitType::Barracks,
        TeamId::RED,
        Point::new(5, 5),
        STATIONARY | crate::enums::unit_flags::BUILDING,
    );
    {
        let unit = state.unit_mut(barracks).unwrap();
        unit.orders = UnitOrder::PowerOn;
        unit.state = UnitOrderState::Init;
    }
    let commando = state
        .spawn_unit(
            UnitType::Infiltrator,
            TeamId::RED,
            Point::new(5, 6),
            MOBILE_LAND_UNIT | SELECTABLE,
        )
        .unwrap();
    let unit = state.unit(commando).unwrap().clone();
    assert_eq!(
        get_receiver_unit(&state, &unit, Point::new(5, 5)),
        Some(barracks)
    );
    assert!(can_receive_units(state.unit(barracks).unwrap()));

    // A tank does not enter the barracks.
    let tank = state
        .spawn_unit(
            UnitType::Tank,
            TeamId::RED,
            Point::new(5, 7),
            MOBILE_LAND_UNIT | SELECTABLE,
        )
        .unwrap();
    let tank_unit = state.unit(tank).unwrap().clone();
    assert_eq!(
        get_receiver_unit(&state, &tank_unit, Point::new(5, 5)),
        None
    );
}

#[test]
fn attack_target_selection_respects_state_and_flags() {
    let mut state = state();
    let attacker = spawn(
        &mut state,
        UnitType::Tank,
        TeamId::RED,
        Point::new(5, 5),
        MOBILE_LAND_UNIT | SELECTABLE,
    );
    let defender = spawn(
        &mut state,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(5, 6),
        MOBILE_LAND_UNIT | SELECTABLE,
    );
    // The target is visible to the attacker (in game — after scanning/reconnaissance).
    state.update_visibility_status(false);
    {
        let unit = state.unit_mut(defender).unwrap();
        unit.orders = UnitOrder::Sentry;
        unit.state = UnitOrderState::ExecutingOrder;
    }
    let attacker_unit = state.unit(attacker).unwrap().clone();
    assert_eq!(
        get_attack_target(&state, &attacker_unit, Point::new(5, 6), false),
        Some(defender)
    );

    // An IDLE unit is not a target.
    state.unit_mut(defender).unwrap().orders = UnitOrder::Idle;
    assert_eq!(
        get_attack_target(&state, &attacker_unit, Point::new(5, 6), false),
        None
    );

    // An empty/off-map cell.
    assert_eq!(
        get_attack_target(&state, &attacker_unit, Point::new(9, 9), false),
        None
    );
    assert_eq!(
        get_attack_target(&state, &attacker_unit, Point::new(-1, 5), false),
        None
    );
}

#[test]
fn group_order_is_dissolved_when_members_are_cleared() {
    let mut state = state();
    let leader = spawn(
        &mut state,
        UnitType::Tank,
        TeamId::RED,
        Point::new(5, 5),
        MOBILE_LAND_UNIT | SELECTABLE,
    );
    let wing = spawn(
        &mut state,
        UnitType::Tank,
        TeamId::RED,
        Point::new(6, 5),
        MOBILE_LAND_UNIT | SELECTABLE,
    );
    assign_unit_group(&mut state, leader, &[wing]);
    assert_eq!(state.group_members(leader), Some(vec![leader, wing]));

    clear_unit_group(&mut state, wing);
    // `UnitInfo::ClearUnitList` (`unitinfo.cpp:1908-1923`): a group that shrinks
    // to a single member dissolves — the survivor clears itself.
    assert_eq!(state.group_members(leader), None);
    clear_unit_group(&mut state, leader);
    assert_eq!(state.group_members(leader), None);
}

#[test]
fn dissolve_group_detaches_every_member_and_resets_the_group_speed() {
    let mut state = state();
    let leader = spawn(
        &mut state,
        UnitType::Tank,
        TeamId::RED,
        Point::new(5, 5),
        MOBILE_LAND_UNIT | SELECTABLE,
    );
    let wing = spawn(
        &mut state,
        UnitType::Tank,
        TeamId::RED,
        Point::new(6, 5),
        MOBILE_LAND_UNIT | SELECTABLE,
    );
    let tail = spawn(
        &mut state,
        UnitType::Tank,
        TeamId::RED,
        Point::new(7, 5),
        MOBILE_LAND_UNIT | SELECTABLE,
    );
    assign_unit_group(&mut state, leader, &[wing, tail]);

    for id in [leader, wing, tail] {
        state.unit_mut(id).expect("unit").group_speed = 9;
    }

    assert_eq!(state.group_members(leader), Some(vec![leader, wing, tail]));
    // Any member anchors the same group (`GetUnitList` is shared).
    assert!(
        dissolve_group(&mut state, wing),
        "the clicked member dissolves the group it belongs to"
    );

    for id in [leader, wing, tail] {
        assert_eq!(
            state.group_members(id),
            None,
            "every member is detached by the reset"
        );
        assert_eq!(
            state.unit(id).expect("unit").group_speed,
            0,
            "`ClearUnitList` drops the shared movement budget (`unitinfo.cpp:1922`)"
        );
    }

    assert!(
        !dissolve_group(&mut state, leader),
        "the group is gone, a second reset is a no-op"
    );
}

#[test]
fn team_unit_by_environments_is_bit_equivalent_to_raw_mobile_masks() {
    let mut state = state();

    // One unit per `SC_UNITS` environment; `spawn_unit` adds the type's
    // flags, so the environment bits of the instances are present.
    let ground = spawn(&mut state, UnitType::Tank, TeamId::RED, Point::new(5, 5), 0);
    let amphibious = spawn(
        &mut state,
        UnitType::Scout,
        TeamId::RED,
        Point::new(6, 5),
        0,
    );
    let air = spawn(
        &mut state,
        UnitType::Fighter,
        TeamId::RED,
        Point::new(7, 5),
        0,
    );
    let sea = spawn(
        &mut state,
        UnitType::Corvette,
        TeamId::RED,
        Point::new(8, 5),
        0,
    );

    // `Access_GetTeamUnit` skips `ORDER_IDLE`.
    for id in [ground, amphibious, air, sea] {
        state.unit_mut(id).expect("unit").orders = UnitOrder::Await;
    }

    let grids = [
        Point::new(5, 5),
        Point::new(6, 5),
        Point::new(7, 5),
        Point::new(8, 5),
        Point::new(9, 5),
    ];

    // Each typed filter over the whole bit band is exactly its raw
    // C++ bit (`SC_UNITS` flags are consistent: without `MOBILE_AIR` together with
    // `MOBILE_LAND/SEA`).
    for (environments, mask) in [
        (
            &[Environment::Ground, Environment::Amphibious][..],
            MOBILE_LAND_UNIT,
        ),
        (&[Environment::Air][..], MOBILE_AIR_UNIT),
        (
            &[Environment::Sea, Environment::Amphibious][..],
            MOBILE_SEA_UNIT,
        ),
        (&[][..], 0),
    ] {
        for grid in grids {
            assert_eq!(
                get_team_unit_by_environments(&state, grid, TeamId::RED, environments),
                get_team_unit(&state, grid, TeamId::RED, mask),
                "{environments:?} / {mask:#05X} / ({}, {})",
                grid.x,
                grid.y
            );
        }
    }

    let found = |grid: Point, environments: &[Environment]| {
        get_team_unit_by_environments(&state, grid, TeamId::RED, environments)
    };

    // The `MOBILE_LAND_UNIT` bit includes amphibians, while `Environment::Ground` —
    // only pure ground units.
    assert_eq!(
        found(Point::new(5, 5), &[Environment::Ground]),
        Some(ground)
    );
    assert_eq!(found(Point::new(6, 5), &[Environment::Ground]), None);
    assert_eq!(found(Point::new(6, 5), &[Environment::Sea]), None);
    assert_eq!(
        found(
            Point::new(6, 5),
            &[Environment::Ground, Environment::Amphibious],
        ),
        Some(amphibious)
    );

    // Air and sea have their own bits without expansion.
    assert_eq!(found(Point::new(7, 5), &[Environment::Air]), Some(air));
    assert_eq!(found(Point::new(8, 5), &[Environment::Sea]), Some(sea));
    assert_eq!(found(Point::new(8, 5), &[Environment::Air]), None);
}

/// `Access_GetApproximateDistance` / `Access_GetSquaredDistance` boundaries.
#[test]
fn distance_helpers_boundaries() {
    assert_eq!(approximate_distance(0, 0), 0);
    assert_eq!(approximate_distance(1, 0), 2);
    assert_eq!(approximate_distance(0, 1), 2);
    assert_eq!(approximate_distance(3, 4), 11);
    assert_eq!(approximate_distance(-3, -4), 11);
    assert_eq!(approximate_distance(-5, 2), 12);
    assert_eq!(approximate_distance(2, -5), 12);
    assert_eq!(
        approximate_distance_points(Point::new(10, 10), Point::new(10, 10)),
        0
    );
    assert_eq!(
        approximate_distance_points(Point::new(10, 10), Point::new(13, 14)),
        11
    );

    assert_eq!(squared_distance(Point::new(0, 0), Point::new(0, 0)), 0);
    assert_eq!(squared_distance(Point::new(0, 0), Point::new(1, 0)), 1);
    assert_eq!(squared_distance(Point::new(0, 0), Point::new(3, 4)), 25);
    assert_eq!(squared_distance(Point::new(5, 5), Point::new(5, 5)), 0);
    // The maximum map diagonal (111,111) still fits in `i32`.
    assert_eq!(
        squared_distance(Point::new(0, 0), Point::new(111, 111)),
        111 * 111 + 111 * 111
    );
}

/// `Access_IsWithinAttackRange` boundaries and the line-of-fire rule for
/// submarines/corvettes.
#[test]
fn attack_range_boundaries() {
    let mut state = state();
    let tank = spawn(
        &mut state,
        UnitType::Tank,
        TeamId::RED,
        Point::new(10, 10),
        MOBILE_LAND_UNIT | SELECTABLE,
    );
    let unit = state.unit(tank).expect("tank").clone();
    // The exact edge is inside (`distance > attack_range` rejects).
    assert!(is_within_attack_range(&state, &unit, Point::new(13, 10), 3));
    assert!(!is_within_attack_range(
        &state,
        &unit,
        Point::new(14, 10),
        3
    ));
    assert!(is_within_attack_range(&state, &unit, Point::new(12, 12), 3));
    assert!(!is_within_attack_range(
        &state,
        &unit,
        Point::new(12, 12),
        2
    ));
    // Range 0 — only the own cell.
    assert!(is_within_attack_range(&state, &unit, Point::new(10, 10), 0));
    assert!(!is_within_attack_range(
        &state,
        &unit,
        Point::new(11, 10),
        0
    ));

    // A submarine may not fire across land; the same cell distance is fine
    // over water.
    let submarine = spawn(
        &mut state,
        UnitType::Submarine,
        TeamId::RED,
        Point::new(20, 20),
        MOBILE_SEA_UNIT | SELECTABLE,
    );
    let submarine = state.unit(submarine).expect("submarine").clone();
    assert!(
        !is_within_attack_range(&state, &submarine, Point::new(23, 20), 3),
        "a land cell blocks the line of fire"
    );
    for y in 18..=22 {
        for x in 18..=22 {
            state.map.surface.set(x, y, Surface::WATER);
        }
    }
    assert!(
        is_within_attack_range(&state, &submarine, Point::new(23, 20), 3),
        "over water the line of fire is clear"
    );
    // A coast cell is allowed as well (`SURFACE_TYPE_COAST`).
    state.map.surface.set(21, 20, Surface::COAST);
    assert!(is_within_attack_range(
        &state,
        &submarine,
        Point::new(23, 20),
        3
    ));
}

/// `UnitsManager_DisableUnit` — the saboteur formula boundaries.
#[test]
fn disable_turns_boundaries() {
    let mut infiltrator = UnitInfo::new(UnitType::Infiltrator, TeamId::RED, UnitId::NO_ID);
    infiltrator.experience = 0;

    // `ATTRIB_TURNS == 0` is unreachable for game types; C++ would divide by
    // zero, the port returns 1.
    let mut target = UnitInfo::new(UnitType::Tank, TeamId::GREEN, UnitId::NO_ID);
    target.base_values.turns = 0;
    assert_eq!(disable_turns(&infiltrator, &target), 1);

    // A stationary target (`ATTRIB_SPEED == 0`) uses the other branch.
    target.base_values.turns = 10;
    target.base_values.speed = 0;
    assert!(disable_turns(&infiltrator, &target) >= 1);

    // A moving target: the result is clamped to at least one turn.
    target.base_values.speed = 5;
    target.base_values.turns = 4;
    target.speed = 20;
    assert_eq!(disable_turns(&infiltrator, &target), 1);
    // More experience never shortens the disable below one turn.
    for experience in [0i16, 1, 4, 8, 16, 100, 1000] {
        infiltrator.experience = experience;
        assert!(
            disable_turns(&infiltrator, &target) >= 1,
            "experience {experience}"
        );
    }

    // The stationary branch uses the **derived** rank: raw 16 → rank 10,
    // `(10 + 8) / 4 = 4`; the raw count would give `(16 + 8) / 4 = 6`.
    target.base_values.speed = 0;
    target.base_values.turns = 4;
    infiltrator.experience = 16;
    assert_eq!(infiltrator.rank(), 10);
    assert_eq!(disable_turns(&infiltrator, &target), 4);
}

/// `UnitsManager_DisableUnit`: the derived rank (`unit->GetExperience()`) scales
/// the disable duration, a stationary target uses `(rank + 8) / ATTRIB_TURNS`, and a
/// mobile target subtracts `ATTRIB_TURNS * speed` — so a slowed target (fewer
/// current movement points) stays disabled longer.
#[test]
fn disable_turns_scale_with_rank_and_target_speed() {
    let mut infiltrator = UnitInfo::new(UnitType::Infiltrator, TeamId::RED, UnitId::NO_ID);
    let mut target = UnitInfo::new(UnitType::Tank, TeamId::GREEN, UnitId::NO_ID);

    // Stationary target: `(rank + 8) / ATTRIB_TURNS`.
    target.base_values.speed = 0;
    target.base_values.turns = 4;
    infiltrator.experience = 0;
    assert_eq!(disable_turns(&infiltrator, &target), 2);
    infiltrator.experience = 8;
    assert_eq!(infiltrator.rank(), 6);
    assert_eq!(disable_turns(&infiltrator, &target), 3);

    // Mobile target: `(SPEED * (rank + 8) - TURNS * speed) / (TURNS * SPEED)`.
    target.base_values.speed = 5;
    target.base_values.turns = 4;
    target.speed = 4;
    infiltrator.experience = 0;
    assert_eq!(disable_turns(&infiltrator, &target), 1);
    // A slowed target (no movement points left) is disabled longer.
    target.speed = 0;
    assert_eq!(disable_turns(&infiltrator, &target), 2);
    // A veteran disables longer for the same target.
    infiltrator.experience = 16;
    assert_eq!(infiltrator.rank(), 10);
    assert_eq!(disable_turns(&infiltrator, &target), 4);
}

/// `Access_GetModifiedSurfaceType` returns the raw byte when no overlay is
/// present — including `AIR` and `NONE`.
#[test]
fn modified_surface_without_overlay() {
    let mut state = state();
    for (grid, value, expected) in [
        (Point::new(0, 0), Surface::NONE, 0u8),
        (Point::new(1, 0), Surface::LAND, SURFACE_TYPE_LAND),
        (Point::new(2, 0), Surface::WATER, SURFACE_TYPE_WATER),
        (Point::new(3, 0), Surface::COAST, SURFACE_TYPE_COAST),
        (
            Point::new(4, 0),
            Surface::AIR,
            crate::access::SURFACE_TYPE_AIR,
        ),
    ] {
        state.map.surface.set(grid.x, grid.y, value);
        assert_eq!(surface_type(&state, grid), expected);
        assert_eq!(modified_surface_type(&state, grid, false), expected);
        assert_eq!(modified_surface_type(&state, grid, true), expected);
    }
    // Off-map: `NONE`.
    assert_eq!(modified_surface_type(&state, Point::new(-1, -1), false), 0);
}

/// Invariant C3 (concrete scenario): a `SUBMARNE` is classified as
/// `TARGET_CLASS_SEA_STEALTH` until a team actually sees it; only then does
/// it become an ordinary water target.
///
/// Oracle: `origins/max-cpp-port/src/access.cpp:724-760` (`Access_GetTargetClass`).
#[test]
fn invariant_c3_submarine_target_class_is_sea_stealth_until_spotted() {
    use crate::enums::unit_flags::{MOBILE_SEA_UNIT, SELECTABLE};

    let mut state = state();
    let submarine = spawn(
        &mut state,
        UnitType::Submarine,
        TeamId::GREEN,
        Point::new(5, 5),
        MOBILE_SEA_UNIT | SELECTABLE,
    );

    assert_eq!(
        target_class(&state, state.unit(submarine).unwrap()),
        TARGET_CLASS_SEA_STEALTH,
        "C3: an unseen submarine must be classified as sea stealth"
    );

    crate::combat::spot_unit(&mut state, submarine, TeamId::RED);

    assert_eq!(
        target_class(&state, state.unit(submarine).unwrap()),
        TARGET_CLASS_WATER,
        "C3: a spotted submarine must become an ordinary water target"
    );
}

// ---------------------------------------------------------------------------
// Group selection and group orders (`UnitInfoGroup`)
// ---------------------------------------------------------------------------

/// A mobile own unit that accepts orders: `ORDER_AWAIT`/`EXECUTING_ORDER`
/// (`Access_MultiSelect` requires the member state, `access.cpp:2215-2219`).
fn spawn_ready(state: &mut GameState, team: TeamId, grid: Point) -> UnitId {
    let id = spawn(
        state,
        UnitType::Tank,
        team,
        grid,
        crate::access::unit_type_flags(UnitType::Tank),
    );
    let mut unit = state.unit(id).expect("unit").clone();
    unit.orders = UnitOrder::Await;
    unit.state = UnitOrderState::ExecutingOrder;
    unit.speed = 10;
    unit.shots = 1;
    state.write_unit(id, unit);
    id
}

/// Map-pixel corners of a frame that covers the cells `(x0, y0)..=(x1, y1)`.
///
/// `Access_MultiSelect` derives the cells with `(bounds.ulx + 16) / 64` …
/// `(bounds.lrx - 16) / 64` (`access.cpp:2183-2186`).
fn frame(x0: i16, y0: i16, x1: i16, y1: i16) -> (Point, Point) {
    let upper = Point::new(x0 * 64, y0 * 64);
    let lower = Point::new(x1 * 64 + 63, y1 * 64 + 63);

    (upper, lower)
}

#[test]
fn multi_select_frames_own_mobile_units_and_snapshots_the_formation() {
    let mut state = state();
    let leader = spawn_ready(&mut state, TeamId::RED, Point::new(5, 5));
    let wing = spawn_ready(&mut state, TeamId::RED, Point::new(6, 5));
    let tail = spawn_ready(&mut state, TeamId::RED, Point::new(5, 6));
    // Enemy inside the frame — never a member.
    let enemy = spawn_ready(&mut state, TeamId::GREEN, Point::new(6, 6));
    // A disabled own unit inside the frame — never a member
    // (`access.cpp:2193-2194`).
    let disabled = spawn_ready(&mut state, TeamId::RED, Point::new(6, 4));
    {
        let mut unit = state.unit(disabled).unwrap().clone();
        unit.orders = UnitOrder::Disable;
        state.write_unit(disabled, unit);
    }

    let (upper, lower) = frame(5, 4, 6, 6);
    let framed = multi_select(&mut state, TeamId::RED, Some(leader), upper, lower);

    assert_eq!(framed, Some(leader), "the anchor leads the group");
    assert_eq!(
        state.group_members(leader),
        Some(vec![leader, wing, tail]),
        "scan order: row by row, own mobile units only"
    );

    for id in [leader, wing, tail] {
        let unit = state.unit(id).expect("member");
        assert_eq!(
            unit.orders,
            UnitOrder::Await,
            "Access_UpdateMultiSelection: the members wait"
        );
        assert_eq!(
            unit.attack_site, unit.grid,
            "the formation slot is the member's own cell"
        );
        assert_eq!(
            state.order_data(id).move_to,
            unit.grid,
            "move_to is the own cell (formation snapshot)"
        );
        assert!(unit.path.is_none(), "the path is dropped");
    }
    assert_eq!(state.group_members(enemy), None, "an enemy is never framed");
    assert_eq!(
        state.group_members(disabled),
        None,
        "a disabled unit is skipped"
    );
}

#[test]
fn multi_select_of_a_single_unit_makes_no_group() {
    let mut state = state();
    let unit = spawn_ready(&mut state, TeamId::RED, Point::new(5, 5));

    let (upper, lower) = frame(5, 5, 5, 5);
    let framed = multi_select(&mut state, TeamId::RED, Some(unit), upper, lower);

    assert_eq!(framed, Some(unit), "the single unit is focused");
    assert_eq!(
        state.group_members(unit),
        None,
        "`if (unit_count == 1) parent->ClearUnitList()` — no group for one unit"
    );
}

#[test]
fn multi_select_limit_is_ten_members() {
    let mut state = state();
    let mut ids = Vec::new();
    // 12 units in one row: the scan stops at the tenth
    // (`unit_count >= 10`, `access.cpp:2234`).
    for x in 0..12i16 {
        ids.push(spawn_ready(&mut state, TeamId::RED, Point::new(5 + x, 5)));
    }

    let (upper, lower) = frame(5, 5, 16, 5);
    let framed = multi_select(&mut state, TeamId::RED, Some(ids[0]), upper, lower);

    assert_eq!(framed, Some(ids[0]));
    assert_eq!(
        state.group_members(ids[0]),
        Some(ids[..10].to_vec()),
        "the limit is ten units"
    );
}

#[test]
fn multi_select_rejects_an_anchor_outside_the_frame() {
    let mut state = state();
    let anchor = spawn_ready(&mut state, TeamId::RED, Point::new(9, 9));
    let first = spawn_ready(&mut state, TeamId::RED, Point::new(5, 5));
    let second = spawn_ready(&mut state, TeamId::RED, Point::new(6, 5));

    let (upper, lower) = frame(5, 5, 6, 5);
    let framed = multi_select(&mut state, TeamId::RED, Some(anchor), upper, lower);

    assert_eq!(
        framed,
        Some(first),
        "the first framed unit becomes the leader (`if (!parent) …`)"
    );
    assert_eq!(state.group_members(first), Some(vec![first, second]));
    assert_eq!(
        state.group_members(anchor),
        None,
        "the outside anchor stays alone"
    );
}

#[test]
fn multi_select_skips_idle_units() {
    let mut state = state();
    let leader = spawn_ready(&mut state, TeamId::RED, Point::new(5, 5));
    let idle = spawn_ready(&mut state, TeamId::RED, Point::new(6, 5));
    {
        let mut unit = state.unit(idle).unwrap().clone();
        unit.orders = UnitOrder::Idle;
        state.write_unit(idle, unit);
    }

    let (upper, lower) = frame(5, 5, 6, 5);
    multi_select(&mut state, TeamId::RED, Some(leader), upper, lower);

    assert_eq!(
        state.group_members(leader),
        None,
        "`Access_GetTeamUnit` skips `ORDER_IDLE`: only the anchor was found"
    );
}

#[test]
fn shift_click_adds_and_removes_members() {
    let mut state = state();
    let leader = spawn_ready(&mut state, TeamId::RED, Point::new(5, 5));
    let wing = spawn_ready(&mut state, TeamId::RED, Point::new(6, 5));
    let third = spawn_ready(&mut state, TeamId::RED, Point::new(7, 5));

    toggle_group_member(&mut state, TeamId::RED, Some(leader), Some(wing));
    assert_eq!(state.group_members(leader), Some(vec![leader, wing]));
    assert_eq!(state.unit(leader).unwrap().attack_site, Point::new(5, 5));

    toggle_group_member(&mut state, TeamId::RED, Some(leader), Some(third));
    assert_eq!(state.group_members(leader), Some(vec![leader, wing, third]));

    // The clicked unit is a member of the selected leader's group: it leaves
    // (`unit2->GetFirstFromUnitList() == unit1` is false — the head is `leader`;
    // a member click is a plain add, so remove the *head* to dissolve).
    toggle_group_member(&mut state, TeamId::RED, Some(leader), Some(leader));
    assert_eq!(
        state.group_members(leader),
        None,
        "clicking the head dissolves the group (`ClearUnitList` cascade)"
    );
}

#[test]
fn shift_click_on_a_member_removes_it_from_the_group() {
    let mut state = state();
    let leader = spawn_ready(&mut state, TeamId::RED, Point::new(5, 5));
    let wing = spawn_ready(&mut state, TeamId::RED, Point::new(6, 5));
    let third = spawn_ready(&mut state, TeamId::RED, Point::new(7, 5));

    toggle_group_member(&mut state, TeamId::RED, Some(leader), Some(wing));
    toggle_group_member(&mut state, TeamId::RED, Some(leader), Some(third));
    assert_eq!(state.group_members(leader), Some(vec![leader, wing, third]));

    // `unit2->GetFirstFromUnitList() == unit1`: the clicked unit is a member of
    // the selected unit's group → it leaves (`unit2->ClearUnitList()`,
    // `game_manager.cpp:6310-6311`).
    toggle_group_member(&mut state, TeamId::RED, Some(leader), Some(wing));
    assert_eq!(
        state.group_members(leader),
        Some(vec![leader, third]),
        "the clicked member leaves the group"
    );
    assert_eq!(state.group_members(wing), None);
}

#[test]
fn shift_click_obeys_the_ten_unit_limit() {
    let mut state = state();
    let mut ids = Vec::new();
    for x in 0..11i16 {
        ids.push(spawn_ready(&mut state, TeamId::RED, Point::new(5 + x, 5)));
    }

    let leader = ids[0];
    for id in &ids[1..10] {
        toggle_group_member(&mut state, TeamId::RED, Some(leader), Some(*id));
    }
    assert_eq!(state.group_member_count(leader), 10);

    toggle_group_member(&mut state, TeamId::RED, Some(leader), Some(ids[10]));
    assert_eq!(
        state.group_member_count(leader),
        10,
        "`units->GetCount() < 10` — the eleventh member is refused"
    );
}

#[test]
fn group_speed_is_the_slowest_member_plus_one() {
    let mut state = state();
    let leader = spawn_ready(&mut state, TeamId::RED, Point::new(5, 5));
    let slow = spawn_ready(&mut state, TeamId::RED, Point::new(6, 5));
    {
        let mut unit = state.unit(slow).unwrap().clone();
        unit.speed = 6;
        state.write_unit(slow, unit);
    }
    {
        let mut unit = state.unit(leader).unwrap().clone();
        unit.speed = 10;
        state.write_unit(leader, unit);
    }

    toggle_group_member(&mut state, TeamId::RED, Some(leader), Some(slow));
    assert!(update_group_speed(&mut state, leader));

    assert_eq!(state.unit(leader).unwrap().group_speed, 7, "min(speed) + 1");
    assert_eq!(state.unit(slow).unwrap().group_speed, 7);

    // A member that is still moving blocks the group order
    // (`Access_UpdateGroupSpeed` returns false, `access.cpp:1200-1204`).
    let mut unit = state.unit(slow).unwrap().clone();
    unit.orders = UnitOrder::Move;
    unit.state = UnitOrderState::InProgress;
    state.write_unit(slow, unit);

    assert!(
        !update_group_speed(&mut state, leader),
        "a moving member blocks the group order"
    );
}

#[test]
fn group_move_keeps_the_formation_relative_to_the_leader() {
    let mut state = state();
    let leader = spawn_ready(&mut state, TeamId::RED, Point::new(10, 10));
    let wing = spawn_ready(&mut state, TeamId::RED, Point::new(12, 10));

    toggle_group_member(&mut state, TeamId::RED, Some(leader), Some(wing));
    assert_eq!(state.group_members(leader), Some(vec![leader, wing]));

    // The leader's order: `ORDER_MOVE`/`INIT` with `move_to` — the state
    // `UnitsManager_InitUnitPath` expects (it runs `Access_GroupAttackOrder`,
    // `units_manager.cpp:4804-4805`).
    let mut unit = state.unit(leader).unwrap().clone();
    unit.orders = UnitOrder::Move;
    unit.state = UnitOrderState::Init;
    state.write_unit(leader, unit);
    state.set_order_data(
        leader,
        crate::game::OrderData {
            move_to: Point::new(20, 20),
            ..state.order_data(leader)
        },
    );

    group_attack_order(&mut state, leader, true);

    assert_eq!(
        state.order_data(leader).move_to,
        Point::new(20, 20),
        "the leader keeps its own target"
    );
    assert_eq!(
        state.order_data(wing).move_to,
        Point::new(22, 20),
        "member target = attack_site - leader.attack_site + leader.move_to"
    );
    assert_eq!(
        state.unit(wing).unwrap().group_speed,
        11,
        "the shared budget is min(speed) + 1"
    );
    assert!(
        state.unit(wing).unwrap().path.is_none(),
        "the path waits for the barrier"
    );
    assert_eq!(
        state.unit(wing).unwrap().state,
        UnitOrderState::NewOrder,
        "the member waits for the start barrier"
    );
}

#[test]
fn group_move_targets_are_clamped_to_the_map() {
    let mut state = state();
    let leader = spawn_ready(&mut state, TeamId::RED, Point::new(10, 10));
    let wing = spawn_ready(&mut state, TeamId::RED, Point::new(12, 10));

    toggle_group_member(&mut state, TeamId::RED, Some(leader), Some(wing));

    let mut unit = state.unit(leader).unwrap().clone();
    unit.orders = UnitOrder::Move;
    unit.state = UnitOrderState::Init;
    state.write_unit(leader, unit);
    // `move_to` off the bottom-right corner: the member's target would be beyond
    // the map and is clamped (`access.cpp:1255-1267`).
    state.set_order_data(
        leader,
        crate::game::OrderData {
            move_to: Point::new(crate::geo::MAP_WIDTH - 1, crate::geo::MAP_HEIGHT - 1),
            ..state.order_data(leader)
        },
    );

    group_attack_order(&mut state, leader, true);

    assert_eq!(
        state.order_data(wing).move_to,
        Point::new(crate::geo::MAP_WIDTH - 1, crate::geo::MAP_HEIGHT - 1),
        "the member's target is clamped to the last cell"
    );
}

#[test]
fn group_order_starts_only_after_every_path_is_ready() {
    let mut state = state();
    let leader = spawn_ready(&mut state, TeamId::RED, Point::new(10, 10));
    let wing = spawn_ready(&mut state, TeamId::RED, Point::new(11, 10));

    toggle_group_member(&mut state, TeamId::RED, Some(leader), Some(wing));

    let mut unit = state.unit(leader).unwrap().clone();
    unit.orders = UnitOrder::Move;
    unit.state = UnitOrderState::Init;
    state.write_unit(leader, unit);
    state.set_order_data(
        leader,
        crate::game::OrderData {
            move_to: Point::new(14, 10),
            ..state.order_data(leader)
        },
    );

    group_attack_order(&mut state, leader, true);

    // The members are in `NEW_ORDER` without paths: the barrier refuses to start
    // them (`Access_ProcessNewGroupOrder`, `access.cpp:2330-2343`).
    assert!(
        !process_new_group_order(&mut state, leader),
        "no member starts before its path is ready"
    );
    assert_eq!(
        state.unit(wing).unwrap().state,
        UnitOrderState::NewOrder,
        "the member waits"
    );

    // Every path request is computed: `PathRequest::Finish` runs the barrier and
    // the group starts (`ORDER_STATE_ISSUING_PATH` → `IN_PROGRESS`).
    crate::pathfinding::poll_results(&mut state);

    for id in [leader, wing] {
        let unit = state.unit(id).expect("member");
        assert!(
            matches!(
                unit.state,
                UnitOrderState::IssuingPath | UnitOrderState::InProgress
            ),
            "after the barrier every member starts, got {:?}",
            unit.state
        );
        assert!(unit.path.is_some(), "every member holds its path");
    }
}

#[test]
fn a_member_without_a_path_leaves_the_group() {
    let mut state = state();
    let leader = spawn_ready(&mut state, TeamId::RED, Point::new(10, 10));
    let wing = spawn_ready(&mut state, TeamId::RED, Point::new(11, 10));

    toggle_group_member(&mut state, TeamId::RED, Some(leader), Some(wing));

    let mut unit = state.unit(leader).unwrap().clone();
    unit.orders = UnitOrder::Move;
    unit.state = UnitOrderState::Init;
    state.write_unit(leader, unit);

    // The leader walks into a corner, the member is ordered onto a water cell it
    // cannot reach: `PathRequest::Finish` finds no path and calls
    // `ClearUnitList` (`pathrequest.cpp:178-182`).
    state.set_order_data(
        leader,
        crate::game::OrderData {
            move_to: Point::new(14, 10),
            ..state.order_data(leader)
        },
    );
    group_attack_order(&mut state, leader, true);

    // A water cell is impassable for a tank.
    state.map.surface.set(13, 10, Surface::WATER);
    state.set_order_data(
        wing,
        crate::game::OrderData {
            move_to: Point::new(13, 10),
            ..state.order_data(wing)
        },
    );
    // Re-request the member's path to the new (unreachable) target.
    state.remove_path_request(wing);
    crate::pathfinding::request_path(&mut state, wing, ACCESS_MODIFIER_SAME_CLASS_BLOCKS);
    crate::pathfinding::poll_results(&mut state);

    assert_eq!(
        state.group_members(wing),
        None,
        "the member without a path left the group"
    );
}

#[test]
fn a_boarding_order_breaks_the_group() {
    use crate::input::{Command, OrderPayload, Packet08Order, PayloadP1, PayloadP2, PayloadP3};

    let mut state = state();
    let leader = spawn_ready(&mut state, TeamId::RED, Point::new(5, 5));
    let wing = spawn_ready(&mut state, TeamId::RED, Point::new(6, 5));
    toggle_group_member(&mut state, TeamId::RED, Some(leader), Some(wing));
    assert_eq!(state.group_members(leader), Some(vec![leader, wing]));

    // `GameManager_SetUnitOrder` (`game_manager.cpp:4183-4185`): a
    // `ORDER_MOVE_TO_UNIT` (boarding a transport) drops the group. In the port the
    // drop lives in the command application so every lockstep peer performs it.
    let unit = state.unit(wing).unwrap().clone();
    let command = Command::Order(Packet08Order {
        unit: wing,
        payload: OrderPayload::P3(PayloadP3 {
            p2: PayloadP2 {
                p1: PayloadP1 {
                    order: UnitOrder::MoveToUnit,
                    state: UnitOrderState::Init,
                    prior_order: unit.orders,
                    prior_state: unit.state,
                    disabled_reaction_fire: false,
                },
                parent_unit: unit.parent_unit,
                experience: unit.experience,
            },
            move_to: Point::new(5, 5),
            fire_on: Point::ZERO,
            enemy_unit: None,
            transfer_cargo: 0,
            stealth_dice_roll: 0,
        }),
    });
    crate::events::apply_command(&mut state, &command);

    assert_eq!(
        state.group_members(wing),
        None,
        "the boarding unit leaves the group"
    );
    assert_eq!(
        state.group_members(leader),
        None,
        "a group of two dissolves (`ClearUnitList` cascade)"
    );
}

#[test]
fn group_selection_leader_is_reported_for_the_hud() {
    let mut state = state();
    let leader = spawn_ready(&mut state, TeamId::RED, Point::new(5, 5));
    let _wing = spawn_ready(&mut state, TeamId::RED, Point::new(6, 5));

    let (upper, lower) = frame(5, 5, 6, 5);
    multi_select(&mut state, TeamId::RED, Some(leader), upper, lower);

    assert_eq!(
        state.take_group_selection(),
        Some(leader),
        "`GameManager_MenuUnitSelect(parent)` focuses the group leader"
    );
    assert_eq!(state.take_group_selection(), None, "the report is one-shot");
}

/// Amphibious units pay the water surcharge (`Access_IsAccessible`,
/// `access.cpp:119-121`): `4 + 8` for every `MOBILE_LAND_UNIT` on water, and only
/// the `SURVEYOR` is exempt (`unit-name-review.md`: a surveyor is "just as fast on
/// water as on land"). A land-only unit may not enter water at all and a sea unit
/// pays the plain `4`.
///
/// Regression for the playtest report "amphibious movement on water is not more
/// expensive": the per-step cost feeds [`crate::unit_order::paths_calculate_step`],
/// where `12` normalizes to `3` movement points and a diagonal water step to
/// `(12 * 3 / 2 + 3) / 4 = 5`.
#[test]
fn amphibious_units_pay_the_water_surcharge() {
    let mut state = state();
    state.map.surface.set(10, 10, Surface::WATER);

    // `SC_UNITS` (PATCHES.RES): SCOUT, CONSTRCT, ENGINEER, SURVEYOR, CLNTRANS are
    // `MOBILE_SEA_UNIT | MOBILE_LAND_UNIT`; CLNTRANS is `ArmouredPersonnelCarrier`.
    let amphibious = [
        UnitType::Scout,
        UnitType::Constructor,
        UnitType::Engineer,
        UnitType::ArmouredPersonnelCarrier,
    ];

    for unit_type in amphibious {
        assert_eq!(
            is_accessible(
                &state,
                unit_type,
                TeamId::RED,
                Point::new(5, 5),
                ACCESS_MODIFIER_NONE
            ),
            4,
            "{unit_type:?}: land"
        );
        assert_eq!(
            is_accessible(
                &state,
                unit_type,
                TeamId::RED,
                Point::new(10, 10),
                ACCESS_MODIFIER_NONE
            ),
            12,
            "{unit_type:?}: an amphibious unit on water pays 4 + 8"
        );
    }

    // The surveyor exception (`unit->GetUnitType() != SURVEYOR`).
    assert_eq!(
        is_accessible(
            &state,
            UnitType::Surveyor,
            TeamId::RED,
            Point::new(10, 10),
            ACCESS_MODIFIER_NONE
        ),
        4,
        "SURVEYOR is just as fast on water as on land"
    );

    // A land-only unit cannot enter water, a sea-only unit pays the plain cost.
    assert_eq!(
        is_accessible(
            &state,
            UnitType::Tank,
            TeamId::RED,
            Point::new(10, 10),
            ACCESS_MODIFIER_NONE
        ),
        0,
        "a tank cannot swim"
    );
    assert_eq!(
        is_accessible(
            &state,
            UnitType::Corvette,
            TeamId::RED,
            Point::new(10, 10),
            ACCESS_MODIFIER_NONE
        ),
        4,
        "a ship pays the base cost on water"
    );
}

/// `UnitsManager_DestroyUnit` casualties (`units_manager.cpp:2233-2272`): a destroyed
/// unit is counted in its team `casualties[unit_type]` — the numbers the Reports
/// `Casualties` tab draws (`ReportMenu::DrawCasualties`, `reportmenu.cpp:732-785`).
///
/// `UnitsManager_BuildClearing` forwards its `mode` as the `count_casualty` flag, so a
/// unit removed with the tape/quick-build menu is not a loss.
#[test]
fn build_clearing_counts_the_casualties_of_a_destroyed_unit() {
    let mut state = state();
    // `INFILTRATOR` leaves no rubble (`UnitsManager_BuildClearing`,
    // `units_manager.cpp:3727-3738`), so the freed slot cannot be reused by the
    // rubble of the destroyed unit and `unit(id)` stays empty.
    let flags = unit_type_flags(UnitType::Infiltrator);
    let unit = spawn(
        &mut state,
        UnitType::Infiltrator,
        TeamId::RED,
        Point::new(5, 5),
        flags,
    );

    build_clearing(&mut state, unit, true);

    assert!(state.unit(unit).is_none(), "the unit is gone");
    assert_eq!(
        state.teams[0].casualties_for(UnitType::Infiltrator as u16),
        1,
        "the destroyed unit is one casualty of its type"
    );

    let removed = spawn(
        &mut state,
        UnitType::Infiltrator,
        TeamId::RED,
        Point::new(6, 5),
        flags,
    );
    build_clearing(&mut state, removed, false);
    assert_eq!(
        state.teams[0].casualties_for(UnitType::Infiltrator as u16),
        1,
        "a removal without count_casualty is not a loss"
    );

    // The C++ filter: only a `SELECTABLE` type is a casualty. `spawn_unit` always
    // merges the `SC_UNITS` type flags, so the bit is cleared on the stored unit.
    let not_selectable = spawn(
        &mut state,
        UnitType::Infiltrator,
        TeamId::RED,
        Point::new(7, 5),
        flags,
    );
    {
        let mut unit = state.unit(not_selectable).cloned().expect("unit");
        unit.flags &= !SELECTABLE;
        state.write_unit(not_selectable, unit);
    }
    build_clearing(&mut state, not_selectable, true);
    assert_eq!(
        state.teams[0].casualties_for(UnitType::Infiltrator as u16),
        1,
        "a unit without SELECTABLE is not counted"
    );
}

/// A transport takes its cargo with it (`units_manager.cpp:2239-2272`): every held
/// unit (`ORDER_IDLE`, `parent == transport`) is counted, plus one nested level of a
/// carried transport.
#[test]
fn a_destroyed_transport_counts_its_held_units() {
    let mut state = state();
    let transport = spawn(
        &mut state,
        UnitType::AirTransport,
        TeamId::RED,
        Point::new(5, 5),
        unit_type_flags(UnitType::AirTransport),
    );
    let first = spawn(
        &mut state,
        UnitType::Tank,
        TeamId::RED,
        Point::new(5, 5),
        unit_type_flags(UnitType::Tank),
    );
    let nested_transport = spawn(
        &mut state,
        UnitType::SeaTransport,
        TeamId::RED,
        Point::new(5, 5),
        unit_type_flags(UnitType::SeaTransport),
    );
    let nested = spawn(
        &mut state,
        UnitType::Artillery,
        TeamId::RED,
        Point::new(5, 5),
        unit_type_flags(UnitType::Artillery),
    );

    for (id, parent) in [
        (first, transport),
        (nested_transport, transport),
        (nested, nested_transport),
    ] {
        let mut unit = state.unit(id).cloned().expect("held unit");
        unit.parent_unit = Some(parent);
        unit.orders = UnitOrder::Idle;
        state.write_unit(id, unit);
    }

    build_clearing(&mut state, transport, true);

    assert_eq!(
        state.teams[0].casualties_for(UnitType::AirTransport as u16),
        1,
        "the transport itself"
    );
    assert_eq!(
        state.teams[0].casualties_for(UnitType::Tank as u16),
        1,
        "a directly held unit"
    );
    assert_eq!(
        state.teams[0].casualties_for(UnitType::SeaTransport as u16),
        1,
        "a held transport"
    );
    assert_eq!(
        state.teams[0].casualties_for(UnitType::Artillery as u16),
        1,
        "a unit held by a held transport (one nested level)"
    );
}
