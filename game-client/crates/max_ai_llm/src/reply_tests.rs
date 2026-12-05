//! Unit tests of the reply validator: schema, semantics, payload assembly, limits (§5.2).

use max_core::enums::{GameStateType, PlayMode, UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::input::{Command, OrderPayload};
use max_core::observer::PlayerView;
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;

use crate::client::ToolCall;
use crate::reply::{resolve_reply, RejectReason, ReplySettings, ToolIntent};

fn world() -> GameUniverse {
    let mut universe = GameUniverse::with_setup(
        max_core::map::Map::new(),
        [
            TeamKind::Player,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_player_team(TeamId::RED);
    universe.set_active_turn_team(TeamId::RED);
    universe.set_game_state(GameStateType::InGame);
    universe.set_turn_counter(3);
    universe.set_rng_seed(7);

    universe
}

fn view(universe: &GameUniverse) -> PlayerView {
    PlayerView::fog_of_war(universe.snapshot(), TeamId::RED).expect("the slot is playable")
}

fn call(tool: &str, arguments: &str) -> ToolCall {
    ToolCall {
        id: "call_1".to_string(),
        name: tool.to_string(),
        arguments: arguments.to_string(),
    }
}

/// A scenario with a builder, a tank, a factory, a mine and one visible enemy.
fn scenario() -> (GameUniverse, u16, u16, u16, u16, u16) {
    let mut universe = world();

    let builder = universe
        .spawn_unit(UnitType::Constructor, TeamId::RED, Point::new(20, 20), 0)
        .expect("constructor");
    let tank = universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(21, 20), 0)
        .expect("tank");
    let factory = universe
        .spawn_unit(
            UnitType::HeavyVehiclePlant,
            TeamId::RED,
            Point::new(22, 20),
            0,
        )
        .expect("factory");
    let mine = universe
        .spawn_unit(UnitType::MiningStation, TeamId::RED, Point::new(23, 20), 0)
        .expect("mine");
    let enemy = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(26, 20), 0)
        .expect("enemy tank");

    {
        let unit = universe.unit_mut(enemy).expect("enemy tank");
        unit.visible_to_team[TeamId::RED.0 as usize] = true;
        unit.spotted_by_team[TeamId::RED.0 as usize] = true;
    }

    (universe, builder.0, tank.0, factory.0, mine.0, enemy.0)
}

fn settings() -> ReplySettings {
    ReplySettings::default()
}

#[test]
fn a_legal_move_is_the_packet_the_menu_sends() {
    let (universe, _, tank, _, _, _) = scenario();
    let view = view(&universe);
    let report = resolve_reply(
        TeamId::RED,
        &view,
        &[call("move", r#"{"unit":2,"to":[25,20]}"#)],
        &settings(),
    );

    assert_eq!(report.rejected_count(), 0, "{:?}", report.rejected);
    assert_eq!(report.accepted_count(), 1);
    assert_eq!(
        report.intents[0],
        ToolIntent::Move {
            unit: tank,
            to: Point::new(25, 20)
        }
    );

    let Command::Order(packet) = &report.commands[0] else {
        panic!("a move is packet 08");
    };

    assert_eq!(packet.unit.0, tank);

    let OrderPayload::P3(p3) = &packet.payload else {
        panic!(
            "ORDER_MOVE is processor 3, got {:?}",
            packet.payload.level()
        );
    };

    assert_eq!(p3.p2.p1.order, UnitOrder::Move);
    assert_eq!(p3.p2.p1.state, UnitOrderState::Init);
    assert_eq!(p3.move_to, Point::new(25, 20));
}

#[test]
fn an_attack_rides_move_to_attack_with_the_visible_enemy() {
    let (universe, _, tank, _, _, enemy) = scenario();
    let view = view(&universe);
    let report = resolve_reply(
        TeamId::RED,
        &view,
        &[call(
            "attack",
            &format!(r#"{{"unit":{tank},"target_unit":{enemy}}}"#),
        )],
        &settings(),
    );

    assert_eq!(report.rejected_count(), 0, "{:?}", report.rejected);

    let Command::Order(packet) = &report.commands[0] else {
        panic!("an attack is packet 08");
    };
    let OrderPayload::P3(p3) = &packet.payload else {
        panic!("ORDER_MOVE_TO_ATTACK is processor 3");
    };

    assert_eq!(p3.p2.p1.order, UnitOrder::MoveToAttack);
    assert_eq!(p3.enemy_unit.map(|unit| unit.0), Some(enemy));
    assert_eq!(p3.move_to, Point::new(26, 20));
}

#[test]
fn an_unknown_tool_is_dropped_with_its_reason() {
    let (universe, _, _, _, _, _) = scenario();
    let view = view(&universe);
    let report = resolve_reply(
        TeamId::RED,
        &view,
        &[call("upgrade", r#"{"unit_type":"TANK"}"#)],
        &settings(),
    );

    assert!(report.commands.is_empty());
    assert_eq!(report.rejected[0].reason, RejectReason::UnknownTool);
    assert_eq!(report.rejected[0].tool, "upgrade");
    assert!(report.rejection_summary().contains("unknown tool"));
}

#[test]
fn an_unknown_field_is_dropped_naming_the_field() {
    let (universe, _, tank, _, _, _) = scenario();
    let view = view(&universe);
    let report = resolve_reply(
        TeamId::RED,
        &view,
        &[call(
            "move",
            &format!(r#"{{"unit":{tank},"to":[20,20],"nuke":true}}"#),
        )],
        &settings(),
    );

    assert!(report.commands.is_empty());
    assert_eq!(report.rejected[0].reason, RejectReason::UnknownField);
    assert!(report.rejected[0].detail.contains("nuke"));
}

#[test]
fn a_foreign_unit_cannot_be_named() {
    let (universe, _, _, _, _, enemy) = scenario();
    let view = view(&universe);
    let report = resolve_reply(
        TeamId::RED,
        &view,
        &[call("move", &format!(r#"{{"unit":{enemy},"to":[25,20]}}"#))],
        &settings(),
    );

    assert!(report.commands.is_empty());
    assert_eq!(report.rejected[0].reason, RejectReason::UnknownOwnUnit);
}

#[test]
fn a_destroyed_unit_is_refused() {
    let (mut universe, _, tank, _, _, _) = scenario();

    universe
        .unit_mut(max_core::unit::UnitId(tank))
        .expect("tank")
        .hits = 0;

    let view = view(&universe);
    let report = resolve_reply(
        TeamId::RED,
        &view,
        &[call("move", &format!(r#"{{"unit":{tank},"to":[25,20]}}"#))],
        &settings(),
    );

    assert_eq!(report.rejected[0].reason, RejectReason::DeadUnit);
}

#[test]
fn a_stationary_unit_cannot_walk() {
    let (universe, _, _, factory, _, _) = scenario();
    let view = view(&universe);
    let report = resolve_reply(
        TeamId::RED,
        &view,
        &[call(
            "move",
            &format!(r#"{{"unit":{factory},"to":[25,20]}}"#),
        )],
        &settings(),
    );

    assert_eq!(report.rejected[0].reason, RejectReason::UnitCannotMove);
}

#[test]
fn a_cell_outside_the_map_is_refused() {
    let (universe, _, tank, _, _, _) = scenario();
    let view = view(&universe);
    let report = resolve_reply(
        TeamId::RED,
        &view,
        &[call("move", &format!(r#"{{"unit":{tank},"to":[-4,999]}}"#))],
        &settings(),
    );

    assert_eq!(report.rejected[0].reason, RejectReason::IllegalDestination);
}

#[test]
fn only_a_builder_of_that_type_can_construct() {
    let (universe, builder, tank, _, _, _) = scenario();
    let view = view(&universe);

    let legal = resolve_reply(
        TeamId::RED,
        &view,
        &[call(
            "build",
            &format!(r#"{{"unit":{builder},"building":"LIGHTPLT","at":[30,30]}}"#),
        )],
        &settings(),
    );

    assert_eq!(legal.rejected_count(), 0, "{:?}", legal.rejected);

    let Command::Order(packet) = &legal.commands[0] else {
        panic!("a construction is packet 08");
    };
    let OrderPayload::P4(p4) = &packet.payload else {
        panic!("ORDER_BUILD is processor 4");
    };

    assert_eq!(p4.p3.p2.p1.order, UnitOrder::Build);
    assert_eq!(p4.p3.move_to, Point::new(30, 30));
    assert_eq!(p4.build_list, vec![UnitType::LightVehiclePlant]);

    let wrong_type = resolve_reply(
        TeamId::RED,
        &view,
        &[call(
            "build",
            &format!(r#"{{"unit":{tank},"building":"LIGHTPLT","at":[30,30]}}"#),
        )],
        &settings(),
    );

    assert_eq!(wrong_type.rejected[0].reason, RejectReason::UnitCannotBuild);

    // A type the builder's table does not contain (a tank is a factory's product, and a
    // constructor cannot build one).
    let wrong_product = resolve_reply(
        TeamId::RED,
        &view,
        &[call(
            "build",
            &format!(r#"{{"unit":{builder},"building":"TANK","at":[30,30]}}"#),
        )],
        &settings(),
    );

    assert_eq!(
        wrong_product.rejected[0].reason,
        RejectReason::UnitCannotBuild
    );
}

#[test]
fn a_factory_produces_what_its_table_allows() {
    let (universe, _, _, factory, _, _) = scenario();
    let view = view(&universe);

    let legal = resolve_reply(
        TeamId::RED,
        &view,
        &[call(
            "produce",
            &format!(r#"{{"unit":{factory},"unit_type":"TANK","repeat":true}}"#),
        )],
        &settings(),
    );

    assert_eq!(legal.rejected_count(), 0, "{:?}", legal.rejected);

    let Command::Order(packet) = &legal.commands[0] else {
        panic!("production is packet 08");
    };
    let OrderPayload::P4(p4) = &packet.payload else {
        panic!("ORDER_BUILD is processor 4");
    };

    assert_eq!(p4.build_list, vec![UnitType::Tank]);
    assert!(p4.repeat_build);

    let not_a_factory = resolve_reply(
        TeamId::RED,
        &view,
        &[call(
            "produce",
            &format!(r#"{{"unit":1,"unit_type":"TANK"}}"#),
        )],
        &settings(),
    );

    assert_eq!(
        not_a_factory.rejected[0].reason,
        RejectReason::UnitCannotProduce
    );

    let not_in_table = resolve_reply(
        TeamId::RED,
        &view,
        &[call(
            "produce",
            &format!(r#"{{"unit":{factory},"unit_type":"FIGHTER"}}"#),
        )],
        &settings(),
    );

    assert_eq!(
        not_in_table.rejected[0].reason,
        RejectReason::UnitCannotProduce
    );
}

#[test]
fn a_mine_accepts_a_valid_allocation_and_refuses_a_bad_one() {
    let (universe, _, _, _, mine, _) = scenario();
    let view = view(&universe);

    let legal = resolve_reply(
        TeamId::RED,
        &view,
        &[call(
            "allocate",
            &format!(r#"{{"unit":{mine},"raw":2,"fuel":1,"gold":0}}"#),
        )],
        &settings(),
    );

    assert_eq!(legal.rejected_count(), 0, "{:?}", legal.rejected);

    let Command::Order(packet) = &legal.commands[0] else {
        panic!("an allocation is packet 08");
    };
    let OrderPayload::P5(p5) = &packet.payload else {
        panic!("ORDER_NEW_ALLOCATE is processor 5");
    };

    assert_eq!(p5.p3.p2.p1.order, UnitOrder::NewAllocate);
    assert_eq!((p5.raw_mining, p5.fuel_mining, p5.gold_mining), (2, 1, 0));

    let over_capacity = resolve_reply(
        TeamId::RED,
        &view,
        &[call(
            "allocate",
            &format!(r#"{{"unit":{mine},"raw":9,"fuel":9,"gold":9}}"#),
        )],
        &settings(),
    );

    assert_eq!(
        over_capacity.rejected[0].reason,
        RejectReason::InvalidAllocation
    );

    let not_a_mine = resolve_reply(
        TeamId::RED,
        &view,
        &[call("allocate", r#"{"unit":1,"raw":1,"fuel":0,"gold":0}"#)],
        &settings(),
    );

    assert_eq!(
        not_a_mine.rejected[0].reason,
        RejectReason::UnitCannotAllocate
    );
}

#[test]
fn a_stop_is_the_await_clear_path_packet() {
    let (universe, _, tank, _, _, _) = scenario();
    let view = view(&universe);
    let report = resolve_reply(
        TeamId::RED,
        &view,
        &[call("stop", &format!(r#"{{"unit":{tank}}}"#))],
        &settings(),
    );

    assert_eq!(report.rejected_count(), 0, "{:?}", report.rejected);

    let Command::Order(packet) = &report.commands[0] else {
        panic!("stop is packet 08");
    };
    let OrderPayload::P3(p3) = &packet.payload else {
        panic!("ORDER_AWAIT is processor 3");
    };

    assert_eq!(p3.p2.p1.order, UnitOrder::Await);
    assert_eq!(p3.p2.p1.state, UnitOrderState::ClearPath);
    assert_eq!(p3.enemy_unit, None);
}

#[test]
fn a_chat_line_is_sanitized_and_bounded() {
    let (universe, _, _, _, _, _) = scenario();
    let view = view(&universe);
    let long = format!("{}\u{7}\u{1b}[31m", "x".repeat(300));
    let arguments = serde_json::json!({ "text": long }).to_string();
    let report = resolve_reply(TeamId::RED, &view, &[call("chat", &arguments)], &settings());

    assert_eq!(report.rejected_count(), 0, "{:?}", report.rejected);

    let Command::Chat(chat) = &report.commands[0] else {
        panic!("chat is packet 18");
    };

    assert_eq!(chat.sender, TeamId::RED);
    assert!(chat.message.chars().count() <= max_drivers::MAX_CHAT_CHARS);
    assert!(
        !chat.message.contains('\u{7}'),
        "control characters are stripped"
    );
    assert!(!chat.message.contains('\u{1b}'));
    assert_eq!(report.chat, 1);
}

#[test]
fn chat_is_rate_limited_and_can_be_disabled() {
    let (universe, _, _, _, _, _) = scenario();
    let view = view(&universe);
    let calls = vec![
        call("chat", r#"{"text":"one"}"#),
        call("chat", r#"{"text":"two"}"#),
        call("chat", r#"{"text":"three"}"#),
    ];
    let report = resolve_reply(
        TeamId::RED,
        &view,
        &calls,
        &ReplySettings {
            max_chat_per_turn: 2,
            allow_chat: true,
            ..ReplySettings::default()
        },
    );

    assert_eq!(report.chat, 2);
    assert_eq!(report.rejected[0].reason, RejectReason::ChatBudgetExceeded);

    let disabled = resolve_reply(
        TeamId::RED,
        &view,
        &[call("chat", r#"{"text":"hi"}"#)],
        &ReplySettings {
            allow_chat: false,
            ..ReplySettings::default()
        },
    );

    assert_eq!(disabled.rejected[0].reason, RejectReason::ChatDisabled);

    let empty = resolve_reply(
        TeamId::RED,
        &view,
        &[call("chat", r#"{"text":"\u{7}"}"#)],
        &settings(),
    );

    assert_eq!(empty.rejected[0].reason, RejectReason::Malformed);
}

#[test]
fn the_turn_order_budget_bounds_the_batch() {
    let (universe, _, tank, _, _, _) = scenario();
    let view = view(&universe);
    let calls: Vec<ToolCall> = (0..5)
        .map(|_| call("move", &format!(r#"{{"unit":{tank},"to":[25,20]}}"#)))
        .collect();
    let report = resolve_reply(
        TeamId::RED,
        &view,
        &calls,
        &ReplySettings {
            max_tool_calls_per_turn: 2,
            ..ReplySettings::default()
        },
    );

    assert_eq!(report.accepted_count(), 2);
    assert_eq!(report.rejected_count(), 3);
    assert_eq!(report.rejected[0].reason, RejectReason::OrderBudgetExceeded);
}

#[test]
fn end_turn_is_a_signal_not_a_command() {
    let (universe, _, _, _, _, _) = scenario();
    let view = view(&universe);
    let report = resolve_reply(TeamId::RED, &view, &[call("end_turn", "{}")], &settings());

    assert!(report.end_turn);
    assert_eq!(report.accepted_count(), 0);
    assert!(report.rejected.is_empty());
}

#[test]
fn malformed_arguments_are_dropped_with_a_reason() {
    let (universe, _, _, _, _, _) = scenario();
    let view = view(&universe);

    for arguments in [
        "not json",
        "[]",
        r#"{"unit":"two","to":[1,1]}"#,
        r#"{"unit":1,"to":[1]}"#,
        r#"{"unit":1,"to":[1,2,3]}"#,
        r#"{"to":[1,1]}"#,
    ] {
        let report = resolve_reply(TeamId::RED, &view, &[call("move", arguments)], &settings());

        assert!(
            report.commands.is_empty(),
            "arguments {arguments} must not build a command"
        );
        assert_eq!(
            report.rejected[0].reason,
            RejectReason::Malformed,
            "arguments {arguments}"
        );
        assert_eq!(report.rejected[0].tool, "move");
    }
}

#[test]
fn an_unknown_type_token_is_refused() {
    let (universe, builder, _, _, _, _) = scenario();
    let view = view(&universe);
    let report = resolve_reply(
        TeamId::RED,
        &view,
        &[call(
            "build",
            &format!(r#"{{"unit":{builder},"building":"my secret tower","at":[30,30]}}"#),
        )],
        &settings(),
    );

    assert_eq!(report.rejected[0].reason, RejectReason::Malformed);

    let lower = resolve_reply(
        TeamId::RED,
        &view,
        &[call(
            "build",
            &format!(r#"{{"unit":{builder},"building":"LightPlt","at":[30,30]}}"#),
        )],
        &settings(),
    );

    assert_eq!(
        lower.rejected_count(),
        0,
        "type tokens are matched case-insensitively"
    );
}
