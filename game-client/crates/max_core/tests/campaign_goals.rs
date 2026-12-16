//! Campaign mission win/loss rules (`SC_C0001`…`SC_C0009`).
//!
//! Each campaign descriptor carries a `winloss_conditions` Lua script
//! (`mission.cpp:107,448-449`, `PATCHES.RES`). The port hardcodes the rules in
//! `max_core::victory::mission`; these tests pin each mission's win, loss and
//! pending branches against the decoded scripts (see
//! `docs/analysis/campaign-oracle.md` §2.3).
//!
//! Oracle: `WinLoss_EvaluateStatus` (`winloss.cpp:53`) through the public
//! `StateRef::evaluate_status`.

use max_core::enums::{Surface, VictoryType, WinLossState};
use max_core::geo::{Point, MAP_TILES};
use max_core::map::{Map, ResourceMap, SurfaceMap};
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;
use max_core::victory::MissionCategory;
use max_core::UnitType;

/// A synthetic campaign match: RED (the local player) is alive with an armed
/// tank, GREEN is the computer, and only the mission index differs.
fn campaign_with(mission: u16, victory_type: VictoryType, limit: i32) -> GameUniverse {
    let map = Map::from_parts(
        SurfaceMap::from_tiles([Surface::LAND; MAP_TILES]),
        ResourceMap::new(),
    );
    let mut state = GameUniverse::with_setup(
        map,
        [
            TeamKind::Player,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    state.set_network_game(false);
    state.set_mission_category(MissionCategory::Campaign);
    state.set_mission_index(mission);
    state.set_victory_type(victory_type);
    state.set_victory_limit(limit);
    state.set_turn_counter(1);
    spawn(&mut state, TeamId::RED, UnitType::Tank);

    state
}

fn campaign(mission: u16) -> GameUniverse {
    campaign_with(mission, VictoryType::Duration, 30)
}

fn spawn(state: &mut GameUniverse, team: TeamId, unit_type: UnitType) {
    let id = state
        .spawn_unit(unit_type, team, Point::new(20, 20), 0)
        .unwrap_or_else(|| panic!("spawn {unit_type:?} for {team:?}"));

    if unit_type == UnitType::Tank && team == TeamId::RED {
        // `HasAttackPower` needs ammo > 0; the synthetic team values may be zero.
        state.unit_mut(id).expect("spawned unit").ammo = 10;
    }
}

fn destroy_type(state: &mut GameUniverse, team: TeamId, unit_type: UnitType) {
    let ids: Vec<_> = state
        .snapshot()
        .unit_ids_in_order()
        .into_iter()
        .filter(|id| {
            state
                .snapshot()
                .unit(*id)
                .is_some_and(|unit| unit.team == team && unit.unit_type == unit_type)
        })
        .collect();

    for id in ids {
        state.destroy_unit(id);
    }
}

fn destroy_team(state: &mut GameUniverse, team: TeamId) {
    let ids: Vec<_> = state
        .snapshot()
        .unit_ids_in_order()
        .into_iter()
        .filter(|id| {
            state
                .snapshot()
                .unit(*id)
                .is_some_and(|unit| unit.team == team)
        })
        .collect();

    for id in ids {
        state.destroy_unit(id);
    }
}

fn red(state: &GameUniverse) -> WinLossState {
    state.snapshot().evaluate_status().team_status[TeamId::RED.0 as usize]
}

/// `SC_C0001`: RED loses when GREEN has no research centre, wins when GREEN has
/// no eco-sphere, and is pending while both are alive.
#[test]
fn campaign_1_requires_the_research_centre_and_destroys_the_eco_spheres() {
    let mut state = campaign(1);
    spawn(&mut state, TeamId::GREEN, UnitType::ResearchCentre);
    spawn(&mut state, TeamId::GREEN, UnitType::EcoSphere);
    assert_eq!(red(&state), WinLossState::Pending);

    destroy_type(&mut state, TeamId::GREEN, UnitType::EcoSphere);
    assert_eq!(red(&state), WinLossState::Won);

    spawn(&mut state, TeamId::GREEN, UnitType::EcoSphere);
    destroy_type(&mut state, TeamId::GREEN, UnitType::ResearchCentre);
    assert_eq!(red(&state), WinLossState::Lost);

    // The base script: a team without military/infrastructure assets is lost.
    let mut dead = campaign(1);
    destroy_team(&mut dead, TeamId::RED);
    assert_eq!(red(&dead), WinLossState::Lost);
}

/// `SC_C0002`: losing a research centre is defeat; otherwise the duration turn
/// limit is victory.
#[test]
fn campaign_2_loses_on_a_research_casualty_and_wins_at_the_turn_limit() {
    let mut state = campaign_with(2, VictoryType::Duration, 30);
    assert_eq!(red(&state), WinLossState::Pending);

    state.set_turn_counter(29);
    assert_eq!(red(&state), WinLossState::Pending);

    state.set_turn_counter(30);
    assert_eq!(red(&state), WinLossState::Won);

    state.teams_mut()[TeamId::RED.0 as usize].casualties[UnitType::ResearchCentre as usize] = 1;
    assert_eq!(red(&state), WinLossState::Lost);
}

/// `SC_C0003`: fewer than two supply trucks loses, two own trucks win, and one
/// own truck is pending only while the infiltrator is alive.
#[test]
fn campaign_3_counts_supply_trucks_and_the_infiltrator() {
    let mut state = campaign(3);
    assert_eq!(red(&state), WinLossState::Lost, "no trucks");

    spawn(&mut state, TeamId::RED, UnitType::SupplyTruck);
    assert_eq!(red(&state), WinLossState::Lost, "one truck in total");

    spawn(&mut state, TeamId::GREEN, UnitType::SupplyTruck);
    assert_eq!(
        red(&state),
        WinLossState::Lost,
        "two trucks in total, one own, no infiltrator"
    );

    spawn(&mut state, TeamId::RED, UnitType::Infiltrator);
    assert_eq!(red(&state), WinLossState::Pending);

    spawn(&mut state, TeamId::RED, UnitType::SupplyTruck);
    assert_eq!(red(&state), WinLossState::Won, "more than one own truck");
}

/// `SC_C0004`, `SC_C0005` and `SC_C0009`: GREEN has zero eco-spheres.
#[test]
fn campaigns_4_5_and_9_win_when_green_has_no_eco_spheres() {
    for mission in [4, 5, 9] {
        let mut state = campaign(mission);
        spawn(&mut state, TeamId::GREEN, UnitType::EcoSphere);
        assert_eq!(red(&state), WinLossState::Pending, "mission {mission}");

        destroy_type(&mut state, TeamId::GREEN, UnitType::EcoSphere);
        assert_eq!(red(&state), WinLossState::Won, "mission {mission}");
    }
}

/// `SC_C0006` and `SC_C0007`: the generic survival script — assets → `GENERIC`,
/// none → `LOST`.
#[test]
fn campaigns_6_and_7_use_the_generic_survival_rule() {
    for mission in [6, 7] {
        let mut state = campaign(mission);
        assert_eq!(red(&state), WinLossState::Generic, "mission {mission}");

        destroy_team(&mut state, TeamId::RED);
        assert_eq!(red(&state), WinLossState::Lost, "mission {mission}");
    }
}

/// `SC_C0008`: fewer than four alien units loses, more than three own aliens
/// wins generically, and the duration limit is a loss otherwise.
#[test]
fn campaign_8_counts_alien_units_and_the_turn_limit() {
    let mut state = campaign_with(8, VictoryType::Duration, 100);
    assert_eq!(red(&state), WinLossState::Lost, "no aliens");

    for unit_type in [
        UnitType::AlienPlane,
        UnitType::AlienTank,
        UnitType::AlienAssaultGun,
    ] {
        spawn(&mut state, TeamId::RED, unit_type);
    }
    assert_eq!(red(&state), WinLossState::Lost, "three aliens in total");

    spawn(&mut state, TeamId::GREEN, UnitType::Juggernaut);
    assert_eq!(red(&state), WinLossState::Pending, "four aliens, three own");

    state.set_turn_counter(100);
    assert_eq!(red(&state), WinLossState::Lost, "the turn limit is a loss");

    let mut over = campaign_with(8, VictoryType::Duration, 100);
    over.set_turn_counter(100);
    for unit_type in [
        UnitType::AlienPlane,
        UnitType::AlienTank,
        UnitType::AlienAssaultGun,
        UnitType::Juggernaut,
    ] {
        spawn(&mut over, TeamId::RED, unit_type);
    }
    assert_eq!(
        red(&over),
        WinLossState::Generic,
        "more than three own aliens overrides the turn limit"
    );
}
