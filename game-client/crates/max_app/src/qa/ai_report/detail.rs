//! Detail rendering and helpers of the QA all-AI GUI observation.
//!
//! Split from `qa/ai_report.rs` under the 800-line production-file lock.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use max_core::enums::UnitOrder;
use max_core::input::{Command, OrderPayload, PayloadP3};
use max_core::team::TeamId;
use max_core::UnitTypeClassify;

use super::slots_line;
use crate::qa::ai_observe::{AiObservation, ObjectInfo, ShotRecord, UnitChange};

/// One described driver command for the per-turn log.
pub(super) struct Described {
    /// Category (`build`, `produce`, `move`, `attack`, `other`).
    pub(super) kind: &'static str,
    /// Human-readable text.
    pub(super) text: String,
}

/// Renders `summary.txt` for the observation.
pub(super) fn render_summary(observation: &AiObservation, app: &crate::App) -> String {
    let mut out = String::new();
    let state_count = observation.shots.iter().filter(|shot| !shot.event).count();
    let event_count = observation.shots.len() - state_count;
    let base_count: usize = observation.shots.iter().map(|shot| shot.bases.len()).sum();
    let final_objects = crate::qa::ai_observe::capture_objects(app.state_ref());

    let _ = writeln!(out, "AI vs AI GUI observation");
    let _ = writeln!(
        out,
        "seed={} rounds={} turn={} game_over={}",
        observation.setup.seed,
        observation.rounds.len(),
        app.state_ref().turn_counter(),
        app.local().is_some_and(|local| local.outcome.is_some())
    );
    let _ = writeln!(out, "slots: {}", slots_line(observation, app));
    let _ = writeln!(
        out,
        "visibility: both drivers Visibility::Full; simulation all_visible={}; presentation nofow",
        app.state_ref().ai().all_visible
    );
    let _ = writeln!(
        out,
        "snapshots: frames={} bases={} (state={} key_events={})",
        observation.shots.len(),
        base_count,
        state_count,
        event_count
    );

    for team in &observation.playing_teams {
        let label = team_label(*team);
        let built = collect_outcome(observation, *team, OutcomeKind::Built);
        let produced = collect_outcome(observation, *team, OutcomeKind::Produced);
        let lost = collect_outcome(observation, *team, OutcomeKind::Lost);
        let _ = writeln!(
            out,
            "{label} built={} produced={} lost={}",
            built.len(),
            produced.len(),
            lost.len()
        );
        write_summary_list(&mut out, label, "built", &built);
        write_summary_list(&mut out, label, "produced", &produced);
        write_summary_list(&mut out, label, "lost", &lost);
    }

    let attacks = attack_counts(observation);
    for team in &observation.playing_teams {
        let label = team_label(*team);
        let count = attacks.orders.get(&team.0).copied().unwrap_or_default();
        let non_unit = attacks
            .non_unit_targets
            .get(&team.0)
            .copied()
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "{label} attack_orders={} non_unit_targets={}",
            count, non_unit
        );
    }

    for team in &observation.playing_teams {
        if let Some(stats) = app.driver_host.stats(*team) {
            let _ = writeln!(
                out,
                "{} stats=Some(DriverStats {{ turns: {}, orders_accepted: {}, orders_rejected: {}, timeouts: {}, fallbacks: {}, failures: {} }})",
                team_label(*team),
                stats.turns,
                stats.orders_accepted,
                stats.orders_rejected,
                stats.timeouts,
                stats.fallbacks,
                stats.failures
            );
        }
    }

    let orders = order_category_counts(observation);
    for team in &observation.playing_teams {
        let label = team_label(*team);
        let count = |kind: &str| orders.get(&(team.0, kind)).copied().unwrap_or_default();
        let _ = writeln!(
            out,
            "{label} orders: build={} produce={} move={} attack={} other={}; turns_without_orders={}",
            count("build"),
            count("produce"),
            count("move"),
            count("attack"),
            count("other"),
            observation
                .rounds
                .iter()
                .filter(|record| record.orders.iter().all(|order| order.team != *team))
                .count()
        );
    }

    for team in &observation.playing_teams {
        let counts = final_counts(&final_objects, *team);
        let site_decals = final_objects
            .values()
            .filter(|object| object.team == *team && is_site_decal(object.unit_type))
            .count();
        let _ = writeln!(
            out,
            "{} final: structures={} mobile={} site_decals={site_decals}",
            team_label(*team),
            counts.0,
            counts.1
        );
    }

    out
}

pub(super) fn render_outcomes(out: &mut String, observation: &AiObservation) {
    for team in &observation.playing_teams {
        let label = team_label(*team);
        let _ = writeln!(out, "### {label}\n");

        for (title, kind) in [
            ("Built structures", OutcomeKind::Built),
            ("Produced units", OutcomeKind::Produced),
            ("Losses", OutcomeKind::Lost),
        ] {
            let entries = collect_outcome(observation, *team, kind);
            let _ = writeln!(out, "**{title}:**");
            if entries.is_empty() {
                let _ = writeln!(out, "- none");
            } else {
                for (turn, change) in entries {
                    let _ = writeln!(out, "- turn {turn}: {}", change_text(&change));
                }
            }
            let _ = writeln!(out);
        }
    }

    let attacks = attack_counts(observation);
    let _ = writeln!(out, "### Combat\n");
    for team in &observation.playing_teams {
        let _ = writeln!(
            out,
            "- {}: {} attack orders, {} against non-unit targets (rubble/effects), \
             {} against units or unknown targets; {} units damaged.",
            team_label(*team),
            attacks.orders.get(&team.0).copied().unwrap_or_default(),
            attacks
                .non_unit_targets
                .get(&team.0)
                .copied()
                .unwrap_or_default(),
            attacks
                .unit_targets
                .get(&team.0)
                .copied()
                .unwrap_or_default(),
            observation
                .rounds
                .iter()
                .map(|record| record
                    .damaged
                    .iter()
                    .filter(|damage| damage.team == *team)
                    .count())
                .sum::<usize>()
        );
    }
    let _ = writeln!(out);

    let orders = order_category_counts(observation);
    let _ = writeln!(out, "### Orders by category\n");
    for team in &observation.playing_teams {
        let count = |kind: &str| orders.get(&(team.0, kind)).copied().unwrap_or_default();
        let no_orders = observation
            .rounds
            .iter()
            .filter(|record| record.orders.iter().all(|order| order.team != *team))
            .count();
        let _ = writeln!(
            out,
            "- {}: build={} produce={} move={} attack={} other={}; turns without orders: {no_orders}.",
            team_label(*team),
            count("build"),
            count("produce"),
            count("move"),
            count("attack"),
            count("other")
        );
    }
    let _ = writeln!(out);
}

pub(super) fn render_final_state(
    out: &mut String,
    observation: &AiObservation,
    app: &crate::App,
    objects: &BTreeMap<u32, ObjectInfo>,
) {
    let state = app.state_ref();
    let _ = writeln!(out, "### Final state (turn {})\n", state.turn_counter());
    for team in &observation.playing_teams {
        let counts = final_counts(objects, *team);
        let gold = state.team_units()[usize::from(team.0)].gold;
        let _ = writeln!(
            out,
            "- {}: {} structures, {} mobile real units; gold={gold}.",
            team_label(*team),
            counts.0,
            counts.1
        );

        let structures = objects
            .iter()
            .filter(|(_, object)| object.team == *team && object.is_unit && !object.is_mobile)
            .map(|(id, object)| {
                format!(
                    "{} #{} @({},{})",
                    crate::buildmenu::unit_name(object.unit_type),
                    id,
                    object.grid.x,
                    object.grid.y
                )
            })
            .collect::<Vec<_>>();
        let _ = writeln!(
            out,
            "  - structures: {}",
            if structures.is_empty() {
                "none".to_string()
            } else {
                structures.join(", ")
            }
        );

        let mobile = objects
            .iter()
            .filter(|(_, object)| object.team == *team && object.is_unit && object.is_mobile)
            .map(|(id, object)| {
                format!(
                    "{} #{} @({},{})",
                    crate::buildmenu::unit_name(object.unit_type),
                    id,
                    object.grid.x,
                    object.grid.y
                )
            })
            .collect::<Vec<_>>();
        let _ = writeln!(
            out,
            "  - mobile: {}",
            if mobile.is_empty() {
                "none".to_string()
            } else {
                mobile.join(", ")
            }
        );

        let team_units = &state.team_units()[usize::from(team.0)];
        for complex in &team_units.complexes {
            let members = state
                .unit_ids_in_order()
                .into_iter()
                .filter_map(|id| state.unit(id))
                .filter(|unit| {
                    unit.team == *team && unit.complex.map(|id| id.0) == Some(complex.id)
                })
                .count();
            let _ = writeln!(
                out,
                "  - complex {}: members={} declared={} raw={} fuel={} gold={} power={} workers={}",
                complex.id,
                members,
                complex.buildings,
                complex.raw,
                complex.fuel,
                complex.gold,
                complex.power,
                complex.workers
            );
        }

        for id in state.unit_ids_in_order() {
            let Some(unit) = state.unit(id) else {
                continue;
            };

            if unit.team != *team
                || !unit.unit_type.is_unit()
                || !max_core::is_factory(unit.unit_type)
            {
                continue;
            }

            let queue = unit
                .build_list
                .iter()
                .map(|unit_type| crate::buildmenu::unit_name(*unit_type))
                .collect::<Vec<_>>()
                .join(", ");
            let complex = unit
                .complex
                .map(|complex| complex.0.to_string())
                .unwrap_or_else(|| "-".to_string());
            let parent = unit
                .parent_unit
                .map(|parent| parent.0.to_string())
                .unwrap_or_else(|| "-".to_string());

            let _ = writeln!(
                out,
                "  - factory {} #{} @({},{}) complex={} queue=[{}] parent={} paused={} btime={} orders={:?}/{:?}",
                crate::buildmenu::unit_name(unit.unit_type),
                id.0,
                unit.grid.x,
                unit.grid.y,
                complex,
                queue,
                parent,
                unit.build_paused,
                unit.build_time,
                unit.orders,
                unit.state
            );
        }
    }

    let sites = objects
        .iter()
        .filter(|(_, object)| is_site_decal(object.unit_type))
        .map(|(id, object)| {
            format!(
                "{:?} #{} team={} @({},{})",
                object.unit_type,
                id,
                team_label(object.team),
                object.grid.x,
                object.grid.y
            )
        })
        .collect::<Vec<_>>();
    let _ = writeln!(out, "### Final construction-site decals\n");
    if sites.is_empty() {
        let _ = writeln!(out, "- none");
    } else {
        for site in sites {
            let _ = writeln!(out, "- {site}");
        }
    }

    let _ = writeln!(out);
}

pub(super) fn is_site_decal(unit_type: max_core::UnitType) -> bool {
    matches!(
        unit_type,
        max_core::UnitType::LargeTape
            | max_core::UnitType::SmallTape
            | max_core::UnitType::LargeSlab
            | max_core::UnitType::SmallSlab
            | max_core::UnitType::LargeCones
            | max_core::UnitType::SmallCones
    )
}

pub(super) fn render_driver_summary(
    out: &mut String,
    observation: &AiObservation,
    app: &crate::App,
) {
    let _ = writeln!(out, "### Driver statistics\n");
    let _ = writeln!(
        out,
        "| Team | Driver | Visibility | Turns | Accepted | Rejected | Timeouts | Fallbacks | Failures |"
    );
    let _ = writeln!(out, "|---|---|---|---|---|---|---|---|---|");

    for team in &observation.playing_teams {
        let driver = observation.setup.team_drivers
            [usize::from(team.0) % observation.setup.team_drivers.len()]
        .as_ref()
        .map(|id| id.as_str().to_string())
        .unwrap_or_else(|| "builtin".to_string());
        let visibility = app
            .driver_host
            .manifest(*team)
            .map(|manifest| format!("{:?}", manifest.fairness))
            .unwrap_or_else(|| "none".to_string());
        let stats = app.driver_host.stats(*team);

        let _ = writeln!(
            out,
            "| {} | `{driver}` | {visibility} | {} | {} | {} | {} | {} | {} |",
            team_label(*team),
            stats.map(|stats| stats.turns).unwrap_or_default(),
            stats.map(|stats| stats.orders_accepted).unwrap_or_default(),
            stats.map(|stats| stats.orders_rejected).unwrap_or_default(),
            stats.map(|stats| stats.timeouts).unwrap_or_default(),
            stats.map(|stats| stats.fallbacks).unwrap_or_default(),
            stats.map(|stats| stats.failures).unwrap_or_default()
        );
    }

    let _ = writeln!(out);
}

#[derive(Clone, Copy)]
enum OutcomeKind {
    Built,
    Produced,
    Lost,
}

fn collect_outcome(
    observation: &AiObservation,
    team: TeamId,
    kind: OutcomeKind,
) -> Vec<(i32, UnitChange)> {
    let mut entries = Vec::new();

    for record in &observation.rounds {
        let source = match kind {
            OutcomeKind::Built => &record.built,
            OutcomeKind::Produced => &record.produced,
            OutcomeKind::Lost => &record.lost,
        };

        for change in source.iter().filter(|change| change.team == team) {
            entries.push((record.turn, change.clone()));
        }
    }

    entries
}

fn write_summary_list(out: &mut String, team: &str, label: &str, entries: &[(i32, UnitChange)]) {
    if entries.is_empty() {
        let _ = writeln!(out, "{team} {label}_list=-");
        return;
    }

    let list = entries
        .iter()
        .map(|(turn, change)| format!("turn {} {}", turn, change_text(change)))
        .collect::<Vec<_>>()
        .join("; ");
    let _ = writeln!(out, "{team} {label}_list={list}");
}

pub(super) fn change_text(change: &UnitChange) -> String {
    format!(
        "{} #{} at ({},{})",
        crate::buildmenu::unit_name(change.unit_type),
        change.id,
        change.grid.x,
        change.grid.y
    )
}

pub(super) fn team_label(team: TeamId) -> &'static str {
    crate::hud::team_name(team)
}

pub(super) fn link(path: &str) -> String {
    format!("[{path}]({path})")
}

pub(super) fn shot_kind(observation: &AiObservation, shot: &ShotRecord) -> String {
    if shot.event {
        let events = observation
            .rounds
            .iter()
            .find(|record| record.turn == shot.turn)
            .map(|record| {
                record
                    .events
                    .iter()
                    .map(|event| event.label())
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_else(|| "event".to_string());
        if events.is_empty() {
            "event".to_string()
        } else {
            events
        }
    } else if observation
        .rounds
        .last()
        .is_some_and(|record| shot.turn > record.turn)
    {
        "final".to_string()
    } else {
        "state".to_string()
    }
}

fn final_counts(objects: &BTreeMap<u32, ObjectInfo>, team: TeamId) -> (usize, usize) {
    let mut structures = 0usize;
    let mut mobile = 0usize;

    for object in objects.values() {
        if object.team != team || !object.is_unit {
            continue;
        }
        if object.is_mobile {
            mobile += 1;
        } else {
            structures += 1;
        }
    }

    (structures, mobile)
}

fn order_category_counts(observation: &AiObservation) -> BTreeMap<(u8, &'static str), usize> {
    let mut counts = BTreeMap::new();

    for record in &observation.rounds {
        for order in &record.orders {
            let kind = describe_order(&order.command, &observation.history)
                .map(|described| described.kind)
                .unwrap_or("other");
            *counts.entry((order.team.0, kind)).or_default() += 1;
        }
    }

    counts
}

#[derive(Default)]
struct AttackCounts {
    orders: BTreeMap<u8, usize>,
    non_unit_targets: BTreeMap<u8, usize>,
    unit_targets: BTreeMap<u8, usize>,
}

fn attack_counts(observation: &AiObservation) -> AttackCounts {
    let mut counts = AttackCounts::default();

    for record in &observation.rounds {
        for order in &record.orders {
            if !crate::qa::ai_observe::is_attack(&order.command) {
                continue;
            }

            *counts.orders.entry(order.team.0).or_default() += 1;
            match attack_target(&order.command, &observation.history) {
                Some(object) if !object.is_unit => {
                    *counts.non_unit_targets.entry(order.team.0).or_default() += 1;
                }
                _ => {
                    *counts.unit_targets.entry(order.team.0).or_default() += 1;
                }
            }
        }
    }

    counts
}

fn attack_target<'a>(
    command: &Command,
    history: &'a BTreeMap<u32, ObjectInfo>,
) -> Option<&'a ObjectInfo> {
    match command {
        Command::Order(packet) => {
            let p3 = payload_p3(&packet.payload)?;
            let enemy = p3.enemy_unit?;

            history.get(&u32::from(enemy.0))
        }
        _ => None,
    }
}

fn payload_p3(payload: &OrderPayload) -> Option<&PayloadP3> {
    match payload {
        OrderPayload::P3(p3) => Some(p3),
        OrderPayload::P4(p4) => Some(&p4.p3),
        OrderPayload::P5(p5) => Some(&p5.p3),
        OrderPayload::P1(_) | OrderPayload::P2(_) | OrderPayload::Empty => None,
    }
}

pub(super) fn describe_order(
    command: &Command,
    history: &BTreeMap<u32, ObjectInfo>,
) -> Option<Described> {
    match command {
        Command::Order(packet) => {
            let id = u32::from(packet.unit.0);
            let issuer = history.get(&id);
            let issuer_text = match issuer {
                Some(object) => format!("{} #{}", object_label(object), id),
                None => format!("unit #{id}"),
            };
            let order = packet.payload.order().unwrap_or(UnitOrder::Order17);

            match order {
                UnitOrder::Build => {
                    let (build_list, target) = match &packet.payload {
                        OrderPayload::P4(p4) => (
                            p4.build_list
                                .iter()
                                .map(|unit_type| crate::buildmenu::unit_name(*unit_type))
                                .collect::<Vec<_>>()
                                .join(", "),
                            Some(p4.p3.move_to),
                        ),
                        _ => (String::new(), None),
                    };
                    let is_factory =
                        issuer.is_some_and(|object| max_core::is_factory(object.unit_type));
                    let kind = if is_factory { "produce" } else { "build" };
                    let mut text = if is_factory {
                        format!("{issuer_text} queues [{build_list}]")
                    } else {
                        format!("{issuer_text} builds [{build_list}]")
                    };
                    if let Some(target) = target.filter(|target| target.x != 0 || target.y != 0) {
                        let _ = write!(text, " at ({},{})", target.x, target.y);
                    }
                    Some(Described { kind, text })
                }
                UnitOrder::Move | UnitOrder::MoveToUnit => {
                    let target = payload_p3(&packet.payload).map(|p3| p3.move_to)?;
                    Some(Described {
                        kind: "move",
                        text: format!("{issuer_text} → ({},{})", target.x, target.y),
                    })
                }
                UnitOrder::MoveToAttack | UnitOrder::Fire => {
                    let p3 = payload_p3(&packet.payload)?;
                    let mut text = format!("{issuer_text} attacks");

                    if let Some(enemy) = p3.enemy_unit {
                        let enemy_id = u32::from(enemy.0);
                        match history.get(&enemy_id) {
                            Some(object) => {
                                let _ = write!(
                                    text,
                                    " {} #{} at ({},{})",
                                    object_label(object),
                                    enemy_id,
                                    object.grid.x,
                                    object.grid.y
                                );
                            }
                            None => {
                                let _ = write!(text, " unit #{enemy_id}");
                            }
                        }
                    } else if order == UnitOrder::Fire {
                        let _ = write!(text, " cell ({},{})", p3.fire_on.x, p3.fire_on.y);
                    } else {
                        let _ = write!(text, " cell ({},{})", p3.move_to.x, p3.move_to.y);
                    }

                    Some(Described {
                        kind: "attack",
                        text,
                    })
                }
                other => {
                    let target = payload_p3(&packet.payload).map(|p3| p3.move_to);
                    let mut text = format!("{issuer_text}: {other:?}");
                    if let Some(target) = target.filter(|target| target.x != 0 || target.y != 0) {
                        let _ = write!(text, " at ({},{})", target.x, target.y);
                    }
                    Some(Described {
                        kind: "other",
                        text,
                    })
                }
            }
        }
        Command::Move(packet) => {
            let id = u32::from(packet.unit.0);
            let issuer_text = history
                .get(&id)
                .map(|object| format!("{} #{}", object_label(object), id))
                .unwrap_or_else(|| format!("unit #{id}"));
            let kind = if matches!(packet.order, UnitOrder::MoveToAttack) {
                "attack"
            } else {
                "move"
            };
            Some(Described {
                kind,
                text: format!(
                    "{issuer_text} → ({},{})",
                    packet.move_to.x, packet.move_to.y
                ),
            })
        }
        other => Some(Described {
            kind: "other",
            text: format!("{other:?}"),
        }),
    }
}

fn object_label(object: &ObjectInfo) -> String {
    if object.is_unit {
        crate::buildmenu::unit_name(object.unit_type).to_string()
    } else {
        format!("{:?}", object.unit_type)
    }
}
