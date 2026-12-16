use super::*;
use crate::enums::{PlayMode, TeamClan};
use crate::game::GameState;
use crate::geo::Point;
use crate::team::{TeamId, TeamKind, TeamUnits};
use crate::unit_values::{ATTRIB_ATTACK, ATTRIB_RANGE, ATTRIB_ROUNDS, ATTRIB_SPEED};

fn state() -> GameState {
    let mut state = GameState::new();
    state.play_mode = PlayMode::TurnBased;
    state.teams[0].team_type = TeamKind::Computer;
    state.teams[1].team_type = TeamKind::Computer;
    state.team_units[0] = TeamUnits::with_clan(TeamClan::Random);
    state.team_units[1] = TeamUnits::with_clan(TeamClan::Random);
    state.ai.settings.opponent = Opponent::Average as u8;
    state.ai.players[0].init(state.ai.settings.opponent);
    state.ai.players[1].init(state.ai.settings.opponent);
    state
}

fn spawn(state: &mut GameState, unit_type: UnitType, team: TeamId, grid: Point) -> UnitId {
    state.spawn_unit(unit_type, team, grid, 0).expect("unit")
}

fn spot(state: &mut GameState, unit: UnitId, team: TeamId) {
    let mut info = state.unit(unit).expect("unit").clone();
    info.set_visible_to_team(team, true);
    state.write_unit(unit, info);
    crate::ai::ai_unit_spotted(state, unit, team);
}

#[test]
fn projected_damage_uses_attack_potential_and_rounds() {
    let world = GameState::new();
    let attacker = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(1));
    let mut target = UnitInfo::new(UnitType::Tank, TeamId::GREEN, UnitId(2));
    target.hits = 7;

    let rounds = attacker.base_values.get_attribute(ATTRIB_ROUNDS);
    let damage = crate::combat::get_attack_damage(&attacker, &target, 0);

    assert_eq!(
        get_projected_damage(&world, &attacker, &target),
        damage * rounds
    );

    // An immobile target outranged by the attacker additionally yields hits - 1.
    target.base_values.set_attribute(ATTRIB_SPEED, 0);
    let target_range = target.base_values.get_attribute(ATTRIB_RANGE);
    let mut longer_reach = attacker.clone();
    longer_reach
        .base_values
        .set_attribute(ATTRIB_RANGE, target_range + 1);

    assert_eq!(
        get_projected_damage(&world, &longer_reach, &target),
        damage * rounds + i32::from(target.hits) - 1
    );
}

/// `AiPlayer_CalculateProjectedDamage`/`GetProjectedDamage` (`aiplayer.cpp:4271`,
/// `:4331`): the shot count follows the range/speed/rounds movement accounting,
/// the scan caps the range of an unseen target, and the caution level extends the
/// reach. The old `rounds * damage` shortcut ignored all three.
#[test]
fn projected_damage_accounts_for_reach_and_the_scan_cap() {
    let mut world = state();
    let attacker = spawn(&mut world, UnitType::Tank, TeamId::RED, Point::new(5, 5));
    let target = spawn(&mut world, UnitType::Tank, TeamId::GREEN, Point::new(9, 5));

    let rounds = world
        .unit(attacker)
        .expect("attacker")
        .base_values
        .get_attribute(ATTRIB_ROUNDS);
    let damage = crate::combat::get_attack_damage(
        world.unit(attacker).expect("attacker"),
        world.unit(target).expect("target"),
        0,
    );

    world.unit_mut(attacker).expect("attacker").shots = rounds as u8;
    {
        let mut target_info = world.unit(target).expect("target").clone();
        target_info.set_visible_to_team(TeamId::RED, true);
        world.write_unit(target, target_info);
    }

    let a = world.unit(attacker).expect("attacker").clone();
    let t = world.unit(target).expect("target").clone();

    assert_eq!(
        crate::ai::strategy::get_projected_damage(&world, &a, &t, CautionLevel::AvoidNextTurnsFire,),
        damage * 4,
        "distance 4 (range 4) with caution 2: two movement shots plus the two next-turn shots"
    );

    world.unit_mut(attacker).expect("attacker").shots = 1;
    let a = world.unit(attacker).expect("attacker").clone();
    let one_shot =
        crate::ai::strategy::get_projected_damage(&world, &a, &t, CautionLevel::AvoidNextTurnsFire);
    assert_eq!(
        one_shot,
        damage * 3,
        "one current shot plus the two next-turn shots, not the full `rounds * damage`"
    );

    world.unit_mut(attacker).expect("attacker").shots = rounds as u8;
    world.unit_mut(target).expect("target").grid = Point::new(10, 5);
    let t = world.unit(target).expect("target").clone();

    assert_eq!(
        crate::ai::strategy::get_projected_damage(&world, &a, &t, CautionLevel::AvoidNextTurnsFire,),
        0,
        "a target one cell beyond the weapon range is not projected, even though the tank can move"
    );

    let long_range = spawn(
        &mut world,
        UnitType::MissileCrawler,
        TeamId::RED,
        Point::new(20, 20),
    );
    let far_target = spawn(
        &mut world,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(28, 20),
    );
    world.unit_mut(long_range).expect("long range").shots = 1;
    {
        let mut target_info = world.unit(far_target).expect("target").clone();
        target_info.set_visible_to_team(TeamId::RED, true);
        world.write_unit(far_target, target_info);
    }
    let long_range_info = world.unit(long_range).expect("long range").clone();
    let far_info = world.unit(far_target).expect("target").clone();
    let far_damage = crate::combat::get_attack_damage(&long_range_info, &far_info, 0);

    assert_eq!(
        crate::ai::strategy::get_projected_damage(
            &world,
            &long_range_info,
            &far_info,
            CautionLevel::AvoidNextTurnsFire,
        ),
        far_damage * 2,
        "a visible target at distance 8 lies inside the missile crawler's range 10"
    );

    {
        let mut target_info = world.unit(far_target).expect("target").clone();
        target_info.set_visible_to_team(TeamId::RED, false);
        world.write_unit(far_target, target_info);
    }
    let hidden_info = world.unit(far_target).expect("target").clone();

    assert_eq!(
        crate::ai::strategy::get_projected_damage(
            &world,
            &long_range_info,
            &hidden_info,
            CautionLevel::AvoidNextTurnsFire,
        ),
        0,
        "the unseen target's range is capped by the scan (4), so distance 8 is not projected"
    );
}

/// `TaskFrontalAttack::Init`/`EndTurn` (`taskfrontalattack.cpp:67,329`): the
/// group task recruits a ready attacker and its turn-end `IssueOrders` calls
/// `AiAttack_EvaluateAttack`, issuing the real attack order. The old stub moved
/// every `Await` unit to a fixed site without evaluating the exchange.
#[test]
fn frontal_attack_issue_orders_engages_a_target_in_range() {
    let mut world = state();
    let attacker = spawn(&mut world, UnitType::Tank, TeamId::RED, Point::new(5, 5));
    let target = spawn(
        &mut world,
        UnitType::Engineer,
        TeamId::GREEN,
        Point::new(8, 5),
    );
    {
        let mut info = world.unit(attacker).expect("attacker").clone();
        info.shots = info.base_values.get_attribute(ATTRIB_ROUNDS) as u8;
        world.write_unit(attacker, info);
    }
    {
        let mut info = world.unit(target).expect("target").clone();
        info.set_visible_to_team(TeamId::RED, true);
        world.write_unit(target, info);
    }
    spot(&mut world, target, TeamId::RED);

    let mut tm = crate::ai::task_manager::TaskManager::new();
    let task_id = tm.append_task(
        &mut world,
        crate::ai::task::Task::new(
            0,
            TeamId::RED,
            None,
            crate::ai::task::TASK_PRIORITY_FRONTAL_ATTACK,
            TaskKind::frontal_attack(0, Point::new(8, 5), CautionLevel::AvoidNextTurnsFire),
        ),
    );

    let units = match &tm.task(task_id).expect("frontal task").kind {
        TaskKind::FrontalAttack { units1, .. } => units1.clone(),
        _ => panic!("frontal task"),
    };
    assert_eq!(units, vec![attacker], "Init must recruit the ready tank");

    tm.task_end_turn(&mut world, task_id);

    assert_eq!(
        world.unit(attacker).expect("attacker").orders,
        UnitOrder::MoveToAttack,
        "IssueOrders must evaluate and engage the target in range"
    );
}

/// `AiAttack_EvaluateAssault` (`aiattack.cpp:852`): an unprofitable assault (the
/// return fire at the firing site exceeds the enemy damage) must create
/// `TaskRetreat` instead of marching into a head-on attack.
#[test]
fn an_unprofitable_assault_retreats_instead_of_charging() {
    let mut world = state();
    let attacker = spawn(&mut world, UnitType::Tank, TeamId::RED, Point::new(5, 5));
    let target = spawn(
        &mut world,
        UnitType::GunTurret,
        TeamId::GREEN,
        Point::new(11, 5),
    );

    // Every cell visible, so the threat map is not masked out by the heat-map
    // visibility pass; the target is spotted by the red player.
    for team in 0..4 {
        let complete = Box::new([1i8; crate::geo::MAP_TILES]);
        let empty = Box::new([0i8; crate::geo::MAP_TILES]);
        world.ai.heat_maps[team].load_v70(&complete, &empty, &empty);
    }

    {
        let mut attacker_info = world.unit(attacker).expect("attacker").clone();
        attacker_info.hits = 1;
        attacker_info.shots = attacker_info.base_values.get_attribute(ATTRIB_ROUNDS) as u8;
        world.write_unit(attacker, attacker_info);
    }
    {
        let mut target_info = world.unit(target).expect("target").clone();
        target_info.shots = target_info.base_values.get_attribute(ATTRIB_ROUNDS) as u8;
        world.write_unit(target, target_info);
    }

    spot(&mut world, target, TeamId::RED);

    let mut tm = crate::ai::task_manager::TaskManager::new();
    let result = crate::ai::attack::evaluate_assault(&mut tm, &mut world, attacker, None);

    assert!(result, "the retreat order is the assault gate's result");
    assert!(
        tm.tasks()
            .iter()
            .any(|task| matches!(task.kind, TaskKind::Retreat { .. })),
        "the gate must create a retreat task, tasks: {:?}",
        tm.tasks()
            .iter()
            .map(|task| task.get_name())
            .collect::<Vec<_>>()
    );
    assert!(
        !tm.tasks()
            .iter()
            .any(|task| { task.parent.is_none() && matches!(task.kind, TaskKind::Move(_)) }),
        "an unprofitable assault must not issue a parentless approach move"
    );
}

#[test]
fn target_flags_without_attacker_match_cpp_bits() {
    let world = GameState::new();

    let mut target = UnitInfo::new(UnitType::Tank, TeamId::GREEN, UnitId(2));
    target.ammo = 10;
    target.set_visible_to_team(TeamId::RED, true);

    let attack = target.base_values.get_attribute(ATTRIB_ATTACK);
    assert!(attack > 0 && attack <= 35);

    let expected = 0xFF - ((((attack / 8) * 8) as u32) + 0x80);
    assert_eq!(
        attack::get_target_flags(&world, None, &target, TeamId::RED),
        expected
    );

    // An unarmed, hidden target: no bits at all.
    target.ammo = 0;
    target.set_visible_to_team(TeamId::RED, false);
    assert_eq!(
        attack::get_target_flags(&world, None, &target, TeamId::RED),
        0xFF
    );
}

#[test]
fn attack_reserve_pools_then_hands_a_unit_to_a_kill_task() {
    let mut world = state();
    let tank = spawn(&mut world, UnitType::Tank, TeamId::RED, Point::new(5, 5));
    let target = spawn(
        &mut world,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(10, 10),
    );
    spot(&mut world, target, TeamId::RED);

    world.with_task_manager(|tm, world| {
        let reserve_id = tm.append_task(
            world,
            super::super::super::Task::new(
                0,
                TeamId::RED,
                None,
                super::super::super::task::TASK_PRIORITY_ATTACK_RESERVE_POOL,
                TaskKind::AttackReserve {
                    units: Vec::new(),
                    site: Point::new(5, 5),
                    total_worth: 0,
                },
            ),
        );

        // No combat task yet: the unit stays in the pool.
        tm.task_add_unit(world, reserve_id, tank);

        match &tm.task(reserve_id).expect("reserve").kind {
            TaskKind::AttackReserve { units, .. } => assert!(units.contains(&tank)),
            _ => panic!("reserve"),
        }
        assert_eq!(tm.unit_task(tank), Some(reserve_id));

        let mut kill = super::super::KillUnitState::default();
        kill.spotted_unit = Some(0);
        kill.target_position = Point::new(10, 10);
        kill.target_type = Some(UnitType::Tank);
        kill.required_damage = 1;
        kill.hits = 20;
        kill.weight_table.add(UnitType::Tank, 1);

        let kill_id = tm.append_task(
            world,
            super::super::super::Task::new(
                0,
                TeamId::RED,
                None,
                super::super::super::task::TASK_PRIORITY_ATTACK_DEFAULT,
                TaskKind::KillUnit(Box::new(kill)),
            ),
        );

        // The reserve redirects the unit to the closest task that can use it.
        tm.task_add_unit(world, reserve_id, tank);

        assert_eq!(tm.unit_task(tank), Some(kill_id));

        match &tm.task(kill_id).expect("kill task").kind {
            TaskKind::KillUnit(state) => {
                assert_eq!(state.units, vec![tank]);
                assert_eq!(state.unit_damages.len(), 1);
                assert!(state.unit_damages[0].damage > 0);
            }
            _ => panic!("kill task"),
        }

        match &tm.task(reserve_id).expect("reserve").kind {
            TaskKind::AttackReserve { units, .. } => assert!(units.is_empty()),
            _ => panic!("reserve"),
        }
    });
}

#[test]
fn attack_readiness_advances_from_wait_to_attack() {
    let mut world = state();
    let tank = spawn(&mut world, UnitType::Tank, TeamId::RED, Point::new(5, 5));
    // A stationary building of the attacker's team makes the mobile target
    // "within reach" (`AiAttack_IsWithinReach`), otherwise the attack is not relevant.
    spawn(
        &mut world,
        UnitType::PowerStation,
        TeamId::RED,
        Point::new(8, 5),
    );

    let target = spawn(&mut world, UnitType::Tank, TeamId::GREEN, Point::new(7, 5));
    {
        let mut info = world.unit(target).expect("target").clone();
        info.hits = 1;
        info.set_visible_to_team(TeamId::RED, true);
        world.write_unit(target, info);
    }
    crate::ai::ai_unit_spotted(&mut world, target, TeamId::RED);

    world.with_task_manager(|tm, world| {
        let attack_id = tm.append_task(
            world,
            super::super::super::Task::new(
                0,
                TeamId::RED,
                None,
                super::super::super::task::TASK_PRIORITY_ATTACK_DEFAULT,
                TaskKind::attack(TeamId::GREEN, Point::new(7, 5), Some(0)),
            ),
        );

        tm.task_begin_turn(world, attack_id);
        let kill_id = match &tm.task(attack_id).expect("attack").kind {
            TaskKind::Attack(state) => state.kill_unit_task.expect("kill task"),
            _ => panic!("attack"),
        };

        tm.task_begin_turn(world, kill_id);

        match &tm.task(kill_id).expect("kill task").kind {
            TaskKind::KillUnit(state) => assert!(state.units.contains(&tank)),
            _ => panic!("kill task"),
        }

        tm.task_end_turn(world, attack_id);

        let op_state = match &tm.task(attack_id).expect("attack").kind {
            TaskKind::Attack(state) => state.op_state,
            _ => panic!("attack"),
        };

        assert!(
            op_state >= attack_state::GATHER_FORCES,
            "readiness must leave WAIT, got {op_state}"
        );
        assert_eq!(
            op_state,
            attack_state::ATTACK,
            "with a visible target in range the attack must reach ATTACK"
        );
    });
}

#[test]
fn attack_assessment_merges_attacks_on_the_same_group() {
    let mut world = state();
    spawn(
        &mut world,
        UnitType::PowerStation,
        TeamId::RED,
        Point::new(10, 5),
    );
    let target_a = spawn(&mut world, UnitType::Tank, TeamId::GREEN, Point::new(7, 5));
    let target_b = spawn(&mut world, UnitType::Tank, TeamId::GREEN, Point::new(8, 5));
    spot(&mut world, target_a, TeamId::RED);
    spot(&mut world, target_b, TeamId::RED);

    world.with_task_manager(|tm, world| {
        let a = tm.append_task(
            world,
            crate::ai::task::Task::new(
                0,
                TeamId::RED,
                None,
                crate::ai::task::TASK_PRIORITY_ATTACK_DEFAULT,
                TaskKind::attack(TeamId::GREEN, Point::new(7, 5), Some(0)),
            ),
        );
        let b = tm.append_task(
            world,
            crate::ai::task::Task::new(
                0,
                TeamId::RED,
                None,
                crate::ai::task::TASK_PRIORITY_ATTACK_DEFAULT,
                TaskKind::attack(TeamId::GREEN, Point::new(8, 5), Some(1)),
            ),
        );

        {
            let player = &mut world.ai.players[TeamId::RED.0 as usize];
            player.spotted_units[0].task = Some(a);
            player.spotted_units[1].task = Some(b);
        }

        // `AiPlayer::DetermineAttack` created both attacks before either
        // assessment ran; the second assessment merges them.
        tm.task_begin_turn(world, a);
        tm.task_begin_turn(world, b);

        assert!(
            !tm.has_task(b),
            "the merged attack must be removed after CopyTargets/Finish"
        );

        let state = match &tm.task(a).expect("surviving attack").kind {
            TaskKind::Attack(state) => (**state).clone(),
            _ => panic!("attack"),
        };

        assert_eq!(
            state.secondary_targets.len(),
            2,
            "the surviving attack must own both kill tasks"
        );

        let mut spotted_units = Vec::new();
        for task_id in &state.secondary_targets {
            let task = tm.task(*task_id).expect("kill task");
            assert_eq!(task.parent, Some(a), "the merged kill task changes parent");
            if let TaskKind::KillUnit(kill) = &task.kind {
                spotted_units.push(kill.spotted_unit.expect("spotted index"));
            }
        }

        spotted_units.sort_unstable();
        assert_eq!(spotted_units, vec![0, 1]);

        assert_eq!(
            world.ai.players[TeamId::RED.0 as usize].spotted_units[1].task,
            Some(a),
            "the merged target must point at the surviving attack"
        );
    });
}

#[test]
fn attack_spawns_support_attack_with_more_than_five_targets() {
    let mut world = state();
    spawn(
        &mut world,
        UnitType::PowerStation,
        TeamId::RED,
        Point::new(8, 5),
    );
    let primary = spawn(&mut world, UnitType::Tank, TeamId::GREEN, Point::new(5, 5));
    spot(&mut world, primary, TeamId::RED);

    let candidate_positions = [
        Point::new(3, 5),
        Point::new(4, 4),
        Point::new(5, 3),
        Point::new(6, 4),
        Point::new(7, 6),
    ];
    for position in candidate_positions {
        let candidate = spawn(&mut world, UnitType::Artillery, TeamId::GREEN, position);
        spot(&mut world, candidate, TeamId::RED);
    }

    world.with_task_manager(|tm, world| {
        let attack = tm.append_task(
            world,
            crate::ai::task::Task::new(
                0,
                TeamId::RED,
                None,
                crate::ai::task::TASK_PRIORITY_ATTACK_DEFAULT,
                TaskKind::attack(TeamId::GREEN, Point::new(5, 5), Some(0)),
            ),
        );
        world.ai.players[TeamId::RED.0 as usize].spotted_units[0].task = Some(attack);

        tm.task_begin_turn(world, attack);

        let (secondary_count, support_id, access_flags) =
            match &tm.task(attack).expect("attack").kind {
                TaskKind::Attack(state) => (
                    state.secondary_targets.len(),
                    state.support_attack_task,
                    state.access_flags,
                ),
                _ => panic!("attack"),
            };

        assert_eq!(
            secondary_count, 6,
            "the primary target plus the five covering defenders"
        );
        let support_id = support_id.expect(">5 secondary targets must create TaskSupportAttack");
        let support_task = tm.task(support_id).expect("support attack");

        assert_eq!(support_task.parent, Some(attack));
        assert_eq!(
            support_task.base_priority,
            crate::ai::task::TASK_PRIORITY_SUPPORT_ATTACK
        );

        tm.task_begin_turn(world, support_id);

        let support_kind = tm.task(support_id).expect("support attack").kind.clone();
        let TaskKind::SupportAttack {
            unit_type1,
            unit_type2,
            unit_flags,
            ..
        } = &support_kind
        else {
            panic!("support attack");
        };

        assert_eq!(*unit_type1, Some(UnitType::SupplyTruck));
        assert_eq!(*unit_type2, Some(UnitType::RepairUnit));
        assert_eq!(*unit_flags, access_flags);

        let obtain = tm
            .tasks()
            .iter()
            .find(|task| {
                task.parent == Some(support_id) && matches!(task.kind, TaskKind::ObtainUnits { .. })
            })
            .expect("the support task must request the supply and repair units");
        let TaskKind::ObtainUnits { units, .. } = &obtain.kind else {
            panic!("obtain units");
        };
        assert_eq!(
            units,
            &vec![UnitType::SupplyTruck, UnitType::RepairUnit],
            "the land group requests a supply truck and a repair unit"
        );

        let truck = spawn(world, UnitType::SupplyTruck, TeamId::RED, Point::new(9, 4));
        world.unit_mut(truck).expect("truck").storage = 0;

        assert!(
            !tm.task_is_unit_usable(world, support_id, truck),
            "TaskSupportAttack::IsUnitUsable is always false"
        );

        tm.task_add_unit(world, support_id, truck);

        let support_kind = tm.task(support_id).expect("support attack").kind.clone();
        let TaskKind::SupportAttack {
            units, unit_type1, ..
        } = &support_kind
        else {
            panic!("support attack");
        };

        assert_eq!(units, &vec![truck]);
        assert_eq!(
            *unit_type1, None,
            "adding the supply truck clears the outstanding supply request"
        );

        let material = tm
            .tasks()
            .iter()
            .find(|task| {
                task.parent == Some(support_id)
                    && matches!(
                        &task.kind,
                        TaskKind::GetMaterials { resource, materials_needed }
                            if resource.requestor == Some(truck) && *materials_needed == 5
                    )
            })
            .expect("a supply truck below 5 storage must request materials");

        assert_eq!(material.team, TeamId::RED);

        tm.task_remove_unit(world, support_id, truck);
        assert!(
            tm.has_task(support_id),
            "the support task stays alive without members"
        );
    });
}

#[test]
fn support_attack_orders_its_truck_to_follow_the_group() {
    let mut world = state();
    let truck = spawn(
        &mut world,
        UnitType::SupplyTruck,
        TeamId::RED,
        Point::new(2, 2),
    );
    let tank = spawn(&mut world, UnitType::Tank, TeamId::RED, Point::new(5, 5));
    spawn(
        &mut world,
        UnitType::PowerStation,
        TeamId::RED,
        Point::new(10, 5),
    );
    let target = spawn(&mut world, UnitType::Tank, TeamId::GREEN, Point::new(8, 5));
    spot(&mut world, target, TeamId::RED);

    // A full load makes AddUnit skip TaskGetMaterials, so the support task is
    // the truck's top task right away.
    world.unit_mut(truck).expect("truck").storage = 10;
    world.unit_mut(truck).expect("truck").orders = UnitOrder::Await;
    world.unit_mut(tank).expect("tank").orders = UnitOrder::Await;

    world.with_task_manager(|tm, world| {
        let attack = tm.append_task(
            world,
            crate::ai::task::Task::new(
                0,
                TeamId::RED,
                None,
                crate::ai::task::TASK_PRIORITY_ATTACK_DEFAULT,
                TaskKind::attack(TeamId::GREEN, Point::new(8, 5), Some(0)),
            ),
        );
        world.ai.players[TeamId::RED.0 as usize].spotted_units[0].task = Some(attack);

        tm.task_begin_turn(world, attack);
        let kill_id = match &tm.task(attack).expect("attack").kind {
            TaskKind::Attack(state) => state.kill_unit_task.expect("kill task"),
            _ => panic!("attack"),
        };
        tm.task_begin_turn(world, kill_id);
        tm.task_end_turn(world, attack);

        {
            let TaskKind::KillUnit(kill) = &tm.task(kill_id).expect("kill task").kind else {
                panic!("kill task");
            };
            assert_eq!(
                kill.units,
                vec![tank],
                "the attack group must own the base tank"
            );
        }

        let support = tm.append_task(
            world,
            crate::ai::task::Task::new(
                0,
                TeamId::RED,
                Some(attack),
                crate::ai::task::TASK_PRIORITY_SUPPORT_ATTACK,
                TaskKind::support_attack(),
            ),
        );
        tm.task_add_unit(world, support, truck);

        assert!(
            tm.task_execute(world, support, truck),
            "IssueOrders must give the supply truck a movement order"
        );

        assert!(
            tm.tasks().iter().any(|task| {
                task.parent == Some(support)
                    && matches!(&task.kind, TaskKind::Move(state) if state.unit == Some(truck))
            }),
            "the truck must get a TaskMove parented to the support task"
        );
    });
}
