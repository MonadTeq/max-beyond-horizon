//! Unit tests of the private ownership helpers of [`crate::ownership`].
//!
//! The acceptance gate **G4** ("a foreign order is dropped") is asserted through the
//! public filter in `max_drivers/tests/ownership_filter.rs`; here the private
//! per-command rules ([`crate::ownership::ownership`]) and the chat sanitizer are
//! pinned one packet at a time.

use max_core::enums::UnitType;
use max_core::geo::Point;
use max_core::input::{
    Command, Packet00TurnBarrier, Packet01FrameBarrier, Packet06FinishedTurn, Packet09TeamState,
    Packet10UpgradeUnitType, Packet11ComplexOrder, Packet13Seed, Packet18Chat, Packet20UpgradeUnit,
    Packet43Rename, Packet45CrcBarrier, Packet50StopUnit, Packet52EndTurnBarrier,
    Packet57GroupSelect,
};
use max_core::observer::Visibility;
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::universe::GameUniverse;
use max_core::{UnitId, UPGRADE_VALUE_COUNT};

use crate::ownership::{ownership, sanitize_chat, RejectReason, MAX_CHAT_CHARS};

/// RED (the driver's slot) and GREEN (the opponent), one unit each.
fn world() -> (GameUniverse, UnitId, UnitId) {
    let mut universe = GameUniverse::with_setup(
        max_core::map::Map::new(),
        [
            TeamKind::Computer,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    for team in [TeamId::RED, TeamId::GREEN] {
        *universe.team_units_mut(team).expect("economy") = TeamUnits::new();
    }

    let own = universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("own tank");
    let foreign = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(40, 40), 0)
        .expect("foreign tank");

    (universe, own, foreign)
}

fn view(universe: &GameUniverse) -> max_core::observer::PlayerView {
    max_core::observer::PlayerView::observe(universe.snapshot(), TeamId::RED, Visibility::FogOfWar)
        .expect("view")
}

#[test]
fn an_own_unit_may_be_ordered_and_a_foreign_one_may_not() {
    let (universe, own, foreign) = world();
    let state = universe.snapshot();

    let own_order = max_core::order_build::order_for_unit(
        state,
        own,
        max_core::enums::UnitOrder::Sentry,
        max_core::enums::UnitOrderState::Init,
    )
    .expect("own order");
    assert_eq!(ownership(state, TeamId::RED, &own_order), Ok(()));

    let foreign_order = max_core::order_build::order_for_unit(
        state,
        foreign,
        max_core::enums::UnitOrder::Sentry,
        max_core::enums::UnitOrderState::Init,
    )
    .expect("foreign order");
    assert_eq!(
        ownership(state, TeamId::RED, &foreign_order),
        Err(RejectReason::ForeignUnit)
    );
}

#[test]
fn an_unknown_unit_is_rejected_rather_than_forwarded() {
    let (universe, _, _) = world();
    let state = universe.snapshot();

    let command = Command::Stop(Packet50StopUnit {
        unit: UnitId(0x7FFF),
    });

    assert_eq!(
        ownership(state, TeamId::RED, &command),
        Err(RejectReason::UnknownUnit)
    );
}

#[test]
fn team_scoped_packets_belong_to_their_own_team() {
    let (universe, own, _) = world();
    let state = universe.snapshot();

    let own_team = [
        Command::FinishedTurn(Packet06FinishedTurn { team: TeamId::RED }),
        Command::UpgradeUnitType(Packet10UpgradeUnitType {
            team: TeamId::RED,
            unit_type: UnitType::Tank,
            values: [0; UPGRADE_VALUE_COUNT],
        }),
        Command::UpgradeUnit(Packet20UpgradeUnit {
            unit: own,
            values: [0; UPGRADE_VALUE_COUNT],
        }),
        Command::Rename(Packet43Rename {
            unit: own,
            name: "tank".to_string(),
        }),
        Command::ComplexOrder(Packet11ComplexOrder {
            team: TeamId::RED,
            complex_id: 1,
            raw: 0,
            fuel: 0,
            gold: 0,
            power: 0,
            workers: 0,
            buildings: 0,
        }),
        Command::Chat(Packet18Chat {
            sender: TeamId::RED,
            message: "hello".to_string(),
        }),
    ];

    for command in &own_team {
        assert_eq!(
            ownership(state, TeamId::RED, command),
            Ok(()),
            "{command:?} must be allowed for its own team"
        );
    }

    // The same packets for GREEN are foreign.
    let foreign = [
        Command::FinishedTurn(Packet06FinishedTurn {
            team: TeamId::GREEN,
        }),
        Command::TeamState(Packet09TeamState {
            team: TeamId::GREEN,
            gold: 0,
            gold_spent_on_upgrades: 0,
            research: state.teams()[TeamId::GREEN.0 as usize].research_topics,
            name: "green".to_string(),
        }),
        Command::Chat(Packet18Chat {
            sender: TeamId::GREEN,
            message: "hello".to_string(),
        }),
    ];

    for command in &foreign {
        assert_eq!(
            ownership(state, TeamId::RED, command),
            Err(RejectReason::ForeignTeam),
            "{command:?} belongs to GREEN"
        );
    }
}

#[test]
fn barriers_seeds_and_selection_are_forbidden_for_a_driver() {
    let (universe, _, _) = world();
    let state = universe.snapshot();

    let forbidden = [
        Command::TurnBarrier(Packet00TurnBarrier {
            team: TeamId::RED,
            counter: 1,
        }),
        Command::FrameBarrier(Packet01FrameBarrier {
            team: TeamId::RED,
            counter: 1,
        }),
        Command::EndTurnBarrier(Packet52EndTurnBarrier {
            team: TeamId::RED,
            counter: 1,
        }),
        Command::CrcBarrier(Packet45CrcBarrier {
            team: TeamId::RED,
            next_turn_index: 1,
            crc16: 0,
        }),
        Command::Seed(Packet13Seed { seed: 7 }),
        Command::GroupSelect(Packet57GroupSelect {
            team: TeamId::RED,
            mode: max_core::input::GroupSelectMode::Dissolve,
            unit: None,
            member: None,
            upper: Point::ZERO,
            lower: Point::ZERO,
        }),
    ];

    for command in &forbidden {
        assert_eq!(
            ownership(state, TeamId::RED, command),
            Err(RejectReason::ForbiddenCommand),
            "{command:?} is lockstep infrastructure, not a game order"
        );
    }

    let _ = view(&universe);
}

#[test]
fn chat_is_stripped_of_control_characters_and_bounded() {
    assert_eq!(sanitize_chat("  hello  "), "hello");
    assert_eq!(sanitize_chat("a\nb\tc"), "abc");
    assert_eq!(sanitize_chat("a\u{0}b"), "ab");

    let long = "x".repeat(MAX_CHAT_CHARS * 2);
    assert_eq!(sanitize_chat(&long).chars().count(), MAX_CHAT_CHARS);
}
