//! Same-turn attacks of the scripted `plugin.bt-tree` driver.
//!
//! # Defect (owner report)
//!
//! A scout/tank that had a standing enemy engineer in weapon range gave
//! `ORDER_MOVE_TO_ATTACK`, closed its turn in the same tick, and the shot went off
//! on the **next** turn: the engine's turn-close drain waited only for movement
//! (`Access_AreTaskEventsPending`, `access.cpp:2270`), so the reaction fire the
//! order had just queued was left for the next team's tick.
//!
//! The tree itself is correct on the target class: `CanEngage`/`EngagePriorityTarget`
//! do not filter by weapon (`pick_engagement` in `bt/tree.rs`), and the oracle's kill
//! task accepts any unit (`TaskKillUnit`, `taskkillunit.cpp:40-55`). The regression is
//! therefore pinned end to end: real driver, real battle packet, real turn close.
//!
//! # Scenario
//!
//! RED `plugin.bt-tree`, GREEN passive. A RED tank and a RED scout stand three cells
//! from a GREEN engineer (in weapon range for both: tank range 4, scout range 3) and
//! the engineer is spotted. The driver's turn is polled, its orders are applied, and
//! the turn is closed immediately. The engineer must take damage while the closing
//! turn is still RED's.

use max_core::enums::unit_flags::{MOBILE_LAND_UNIT, SELECTABLE};
use max_core::enums::{GameStateType, PlayMode, Surface, UnitOrder, UnitType};
use max_core::game::SlotDriver;
use max_core::geo::{Point, MAP_TILES};
use max_core::input::{Command, OrderPayload};
use max_core::map::{Map, ResourceMap, SurfaceMap};
use max_core::observer::{PlayerView, Visibility};
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;

use max_drivers::bt::{fair_training_manifest, BtDriver};
use max_drivers::event::EventDriverSettings;
use max_drivers::{DriverConfig, DriverHost, DriverTurnOutcome, EventDriverHost};

fn land_world() -> GameUniverse {
    let mut universe = GameUniverse::with_setup(
        Map::from_parts(
            SurfaceMap::from_tiles([Surface::LAND; MAP_TILES]),
            ResourceMap::new(),
        ),
        [
            TeamKind::Computer,
            TeamKind::Player,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    universe.set_network_game(false);
    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_player_team(TeamId::GREEN);
    universe.set_game_state(GameStateType::InGame);
    universe.set_turn_counter(1);
    universe.set_active_turn_team(TeamId::RED);
    universe.set_rng_seed(0x5EED_0A11);
    universe
}

fn spawn(
    universe: &mut GameUniverse,
    unit_type: UnitType,
    team: TeamId,
    cell: Point,
) -> max_core::UnitId {
    universe
        .spawn_unit(unit_type, team, cell, MOBILE_LAND_UNIT | SELECTABLE)
        .unwrap_or_else(|| panic!("spawn {unit_type:?}"))
}

/// The `ORDER_MOVE_TO_ATTACK` packets of a batch, as `(unit, enemy)`.
fn attack_orders(commands: &[Command]) -> Vec<(u16, Option<max_core::UnitId>)> {
    let mut attacks = Vec::new();

    for command in commands {
        let Command::Order(packet) = command else {
            continue;
        };

        if let OrderPayload::P3(p3) = &packet.payload {
            if p3.p2.p1.order == UnitOrder::MoveToAttack {
                attacks.push((packet.unit.0, p3.enemy_unit));
            }
        }
    }

    attacks
}

#[test]
fn a_standing_enemy_engineer_is_attacked_in_the_driver_turn() {
    for attacker_type in [UnitType::Tank, UnitType::Scout] {
        let mut universe = land_world();
        let attacker = spawn(
            &mut universe,
            attacker_type,
            TeamId::RED,
            Point::new(10, 10),
        );
        let engineer = spawn(
            &mut universe,
            UnitType::Engineer,
            TeamId::GREEN,
            Point::new(13, 10),
        );
        // The tank scans 4 cells and the scout 9; the engineer is 3 cells east.
        universe.update_visibility_status(false);
        universe.set_slot_driver(TeamId::RED, SlotDriver::External);

        let start = PlayerView::observe(universe.snapshot(), TeamId::RED, Visibility::FogOfWar)
            .expect("view");
        assert!(
            start.visible_units.iter().any(|unit| unit.id == engineer.0),
            "{attacker_type:?}: the engineer must be visible to the driver"
        );

        let mut host = DriverHost::new();
        let mut settings = EventDriverSettings::default().inline();
        settings.watchdog = std::time::Duration::from_secs(5);
        let adapter = EventDriverHost::new(BtDriver::training(), fair_training_manifest())
            .with_settings(settings);
        host.install(
            TeamId::RED,
            Box::new(adapter),
            DriverConfig::for_slot(TeamId::RED).with_match_seed(7),
        )
        .expect("the training driver installs for a computer slot");
        assert!(host.begin_turn(TeamId::RED, &start), "the driver leads RED");

        let mut attacked = false;

        // The driver thinks, the host applies the batch (`App::flush_orders`), until the
        // tree closes the turn — the frame loop of `local_driver_clock`.
        for _ in 0..8 {
            let view = PlayerView::observe(universe.snapshot(), TeamId::RED, Visibility::FogOfWar)
                .expect("view");
            let report = host.poll_turn(TeamId::RED, &view, universe.snapshot());

            attacked |= attack_orders(&report.orders)
                .iter()
                .any(|(unit, enemy)| *unit == attacker.0 && *enemy == Some(engineer));

            for command in &report.orders {
                universe.apply_now(command.clone());
            }

            if report.outcome == DriverTurnOutcome::EndTurn {
                break;
            }
        }

        assert!(
            attacked,
            "{attacker_type:?}: the tree must order ORDER_MOVE_TO_ATTACK on the standing \
             engineer"
        );

        let hits_before = universe
            .snapshot()
            .unit(engineer)
            .map(|unit| unit.hits)
            .expect("engineer alive");

        // The tree closes the turn on the next poll; the close must wait for the attack.
        universe.end_local_turn(TeamId::RED);
        assert!(
            universe.turn_close_pending(),
            "{attacker_type:?}: the turn close must wait for the shot"
        );

        let mut ticks = 0;
        while universe.turn_close_pending() {
            universe.tick();
            ticks += 1;
            assert!(
                ticks < 400,
                "{attacker_type:?}: the turn close did not settle in 400 ticks"
            );
        }

        let hits_after = universe.snapshot().unit(engineer).map(|unit| unit.hits);

        assert!(
            hits_after.map(|hits| hits < hits_before).unwrap_or(true),
            "{attacker_type:?}: the standing engineer must be hit in the driver's turn \
             (before {hits_before}, after {hits_after:?}, {ticks} ticks)"
        );
        assert_eq!(
            universe.snapshot().active_turn_team(),
            TeamId::RED,
            "{attacker_type:?}: the next team must not have started"
        );
    }
}
