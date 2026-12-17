//! Owner repro `saves/save4.dta` (turn 41): the AI base is split into four
//! complexes, the gold refinery and the mine have no connector between them and
//! the factory produces nothing.
//!
//! # Root cause
//!
//! The connection assistant (`TaskConnectionAssistant` →
//! `TaskManageBuildings::ReconnectBuildings`, `taskmanagebuildings.cpp:2441-2519`)
//! already orders the `CNCT_4W` cells, but the only engineer that can build them
//! is taken by `TaskGetMaterials` of the light plant. The fetch treated a raw
//! carrying truck as a supplier that must first walk to the warehouse and load
//! (`TaskGetResource::ChooseSource`, `taskgetresource.cpp:24-51`, makes the truck
//! itself the source of its own cargo), and its minimum-distance move to the
//! occupied warehouse cell never completes. The connector plan then stays in
//! `CREATE_BUILDING_STATE_MOVING_TO_SITE` forever.
//!
//! A second gap appears once the connector is actually finished: `SpawnNewUnit`
//! must call the builder's AI task (`GetTask()->AddUnit(*utility_unit)`,
//! `unitinfo.cpp:3580`). Without it the `TaskCreateBuilding` of the connector
//! stays alive, asks for more material and re-builds on the occupied cell; the
//! engineer never moves on to the next connector of the chain.
//!
//! The fixture is the owner's local save (git-ignored); without it the test is a
//! no-op, like the other local repros.

use max_core::ai::TaskKind;
use max_core::enums::{UnitOrder, UnitType};
use max_core::events;
use max_core::game::TurnEvent;
use max_core::geo::Point;
use max_core::save::SaveFile;
use max_core::team::TeamId;
use max_core::universe::GameUniverse;
use max_core::UnitId;

/// The AI team of `save4.dta` (team 0 is the human RED seat).
const AI_TEAM: TeamId = TeamId(1);

/// Loads `saves/save4.dta` when the owner's local save is present.
///
/// The owner's local slot is shared by several repro saves. This regression pins
/// the turn-41 "connectivity bug" fixture; another file placed in the same slot
/// (e.g. the 2026-12-17 "bugz" save) must not be run through its assertions.
fn load_save4() -> Option<GameUniverse> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../saves/save4.dta");
    let bytes = std::fs::read(path).ok()?;
    let save = SaveFile::parse(&bytes).ok()?;
    let name = &save.header.save_name;
    let name = &name[..name
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(name.len())];

    if name != b"connectivity bug" {
        return None;
    }

    Some(GameUniverse::from_save(&save))
}

/// One round through the team-turn machine; a computer turn closes itself when
/// the AI has no pending work. Returns `true` when the match ended.
fn play_round(universe: &mut GameUniverse) -> bool {
    universe.begin_round();

    for _ in 0..8 {
        match universe.next_team() {
            TurnEvent::Human(team) => {
                universe.submit(events::command_finished_turn(team));
                universe.tick();
                universe.enter_end_turn();
            }
            TurnEvent::Computer(team) | TurnEvent::Driver(team) => {
                let mut ticks = 0usize;
                while ticks < 20_000 {
                    if universe.snapshot().teams()[team.0 as usize].finished_turn {
                        break;
                    }
                    universe.tick();
                    ticks += 1;
                }

                if !universe.snapshot().teams()[team.0 as usize].finished_turn {
                    universe.submit(events::command_finished_turn(team));
                    universe.tick();
                }

                universe.enter_end_turn();
            }
            TurnEvent::RoundClosed => return false,
            TurnEvent::GameOver => return true,
        }
    }

    false
}

fn team_unit(universe: &GameUniverse, unit_type: UnitType, grid: Option<Point>) -> Option<UnitId> {
    let state = universe.snapshot();
    state.unit_ids_in_order().into_iter().find(|id| {
        state.unit(*id).is_some_and(|unit| {
            unit.team == AI_TEAM
                && unit.unit_type == unit_type
                && grid.is_none_or(|grid| unit.grid == grid)
        })
    })
}

fn complex_of(universe: &GameUniverse, unit: UnitId) -> Option<max_core::team::ComplexId> {
    universe.snapshot().unit(unit).and_then(|unit| unit.complex)
}

#[test]
fn save4_ai_base_connects_and_starts_production() {
    let Some(mut universe) = load_save4() else {
        return;
    };

    // The save sits at turn 41 of a 50-turn Duration mission. Extend the limit
    // (test setup only): the factory is built after turn 50, and its first
    // production order has to be observed after that.
    universe.set_victory_limit(200);

    // Preconditions: the save's refiner `(57,51)` and mine `(59,53)` are in two
    // different complexes and no connector is in either of them.
    let refinery = team_unit(&universe, UnitType::GoldRefinery, None).expect("the save's refinery");
    let mine = team_unit(&universe, UnitType::MiningStation, Some(Point::new(59, 53)))
        .expect("the save's main mine");
    assert_ne!(
        complex_of(&universe, refinery),
        complex_of(&universe, mine),
        "the repro starts with the refinery and the mine in different complexes"
    );

    let mut plant = None;
    for _ in 0..35 {
        if play_round(&mut universe) {
            break;
        }

        let candidate = team_unit(&universe, UnitType::LightVehiclePlant, None);

        let Some(plant_id) = candidate else {
            continue;
        };

        let refinery_complex = complex_of(&universe, refinery);
        let mine_complex = complex_of(&universe, mine);
        let plant_complex = complex_of(&universe, plant_id);

        let merged = refinery_complex.is_some()
            && refinery_complex == mine_complex
            && refinery_complex == plant_complex;

        let producing = universe
            .snapshot()
            .unit(plant_id)
            .map(|unit| unit.orders == UnitOrder::Build && !unit.build_list.is_empty())
            .unwrap_or(false);

        if merged && producing {
            plant = Some(plant_id);
            break;
        }
    }

    let plant = plant.expect(
        "the AI base must connect the refinery, mine and factory and start factory production",
    );

    let snapshot = universe.snapshot();
    let refinery_complex = snapshot.unit(refinery).and_then(|unit| unit.complex);
    let mine_complex = snapshot.unit(mine).and_then(|unit| unit.complex);
    let plant_complex = snapshot.unit(plant).and_then(|unit| unit.complex);

    assert!(
        refinery_complex.is_some(),
        "the refinery belongs to a complex"
    );
    assert_eq!(
        refinery_complex, mine_complex,
        "a connector merges the gold refinery and the mine into one complex"
    );
    assert_eq!(
        refinery_complex, plant_complex,
        "the factory joins the same complex and shares its raw material"
    );

    let connected_connector = snapshot.unit_ids_in_order().into_iter().any(|id| {
        snapshot.unit(id).is_some_and(|unit| {
            unit.team == AI_TEAM
                && unit.unit_type == UnitType::Connector
                && unit.complex == refinery_complex
        })
    });
    assert!(
        connected_connector,
        "the merged complex contains a built CNCT_4W"
    );

    let plant_unit = snapshot.unit(plant).expect("factory");
    assert_eq!(
        plant_unit.orders,
        UnitOrder::Build,
        "the factory starts a production order"
    );
    assert!(
        !plant_unit.build_list.is_empty(),
        "the factory production queue is not empty"
    );

    // `unitinfo.cpp:3580`: a finished connector notifies the builder's AI task,
    // so no `TaskCreateBuilding(Connector)` may stay planned on a cell that
    // already carries a connector.
    for task in snapshot.ai().task_manager.tasks() {
        let TaskKind::CreateBuilding {
            unit_type: UnitType::Connector,
            site,
            ..
        } = &task.kind
        else {
            continue;
        };

        let already_built = snapshot.units_at(*site).iter().any(|id| {
            snapshot
                .unit(*id)
                .is_some_and(|unit| unit.team == AI_TEAM && unit.unit_type == UnitType::Connector)
        });

        assert!(
            !already_built,
            "finished connector task {} is still planned on its occupied cell {site:?}",
            task.id
        );
    }
}
