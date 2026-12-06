//! Telemetry helpers of the deterministic core (Ar9/D13).
//!
//! The `tracing` spans live on the public [`crate::universe::GameUniverse`]
//! methods ([`crate::universe::GameUniverse::tick`] and
//! [`crate::universe::GameUniverse::process_orders`]); the four metrics of
//! `docs/qa/telemetry-catalog.md` §3 are recorded through the process-global
//! OpenTelemetry meter that `max_app::telemetry` installs under `--debug-trace`.
//!
//! * **Observation only** — nothing here reads or writes simulation state, and
//!   nothing enters `snapshot_bytes`/the CRC. The functions are no-ops unless
//!   the `telemetry` feature is compiled in *and* a meter provider is installed.
//! * **HR-3.4** — the only wall-clock read is `Instant::now()` in the facade
//!   (`universe_lifecycle.rs`/`universe_turn.rs`), never inside `GameState`:
//!   the duration is an observer value, not simulation state.
//! * **Names are the catalog** — the four metric names are defined in one place
//!   here (A8/§11.8.2) and must not be forked at a call site.

#[cfg(feature = "telemetry")]
use crate::enums::AiStrategy;
use crate::team::TeamId;

/// `game_tick_duration_seconds` — histogram of one `GameUniverse::tick` call.
pub const GAME_TICK_DURATION_SECONDS: &str = "game_tick_duration_seconds";
/// `units_active` — gauge of live units per team.
pub const UNITS_ACTIVE: &str = "units_active";
/// `commands_processed_total` — counter of applied/rejected commands.
pub const COMMANDS_PROCESSED_TOTAL: &str = "commands_processed_total";
/// `ai_strategy_switches_total` — counter of `AiStrategy` transitions.
pub const AI_STRATEGY_SWITCHES_TOTAL: &str = "ai_strategy_switches_total";

/// The catalog team label (`red`/`green`/`blue`/`gray`/`alien`).
///
/// A bounded attribute value: the team index is the only input, so the metric
/// cardinality stays flat regardless of unit count.
pub fn team_label(team: TeamId) -> &'static str {
    match team.0 {
        0 => "red",
        1 => "green",
        2 => "blue",
        3 => "gray",
        _ => "alien",
    }
}

/// The catalog strategy label (the `AiStrategy` discriminant, snake_case).
#[cfg(feature = "telemetry")]
fn strategy_label(strategy: AiStrategy) -> &'static str {
    match strategy {
        AiStrategy::Random => "random",
        AiStrategy::Defensive => "defensive",
        AiStrategy::Missiles => "missiles",
        AiStrategy::Air => "air",
        AiStrategy::Sea => "sea",
        AiStrategy::ScoutHorde => "scout_horde",
        AiStrategy::TankHorde => "tank_horde",
        AiStrategy::FastAttack => "fast_attack",
        AiStrategy::CombinedArms => "combined_arms",
        AiStrategy::Espionage => "espionage",
    }
}

/// The `type` attribute — the `Command` discriminator (the APPL packet).
///
/// The values are snake_case so they are stable for the exporter and the tests
/// (`docs/qa/telemetry-catalog.md` §3/§6). The catalog's A8 row names the
/// attribute `type` (not `command_kind`); the label function keeps the
/// `PacketKind` return type, so the attribute key and the value source stay
/// separate.
#[cfg(feature = "telemetry")]
pub(crate) fn command_kind_label(kind: crate::input::PacketKind) -> &'static str {
    use crate::input::PacketKind;

    match kind {
        PacketKind::BarrierTurn => "barrier_turn",
        PacketKind::BarrierFrame => "barrier_frame",
        PacketKind::FinishedTurn => "finished_turn",
        PacketKind::OrderUnit => "order_unit",
        PacketKind::TeamState => "team_state",
        PacketKind::UpgradeUnitType => "upgrade_unit_type",
        PacketKind::ComplexOrder => "complex_order",
        PacketKind::MissionSupply => "mission_supply",
        PacketKind::Seed => "seed",
        PacketKind::DeployUnit => "deploy_unit",
        PacketKind::Chat => "chat",
        PacketKind::UpgradeUnit => "upgrade_unit",
        PacketKind::MoveWithPath => "move_with_path",
        PacketKind::MoveFinished => "move_finished",
        PacketKind::Rename => "rename",
        PacketKind::GroupSelect => "group_select",
        PacketKind::CrcBarrier => "crc_barrier",
        PacketKind::StopUnit => "stop_unit",
        PacketKind::EndTurnBarrier => "end_turn_barrier",
        PacketKind::ComplexSummary => "complex_summary",
    }
}

/// Records one `game_tick_duration_seconds` sample.
///
/// `phase` is the catalog phase (`begin`/`economy`/`orders`/`end`). The tick
/// does not report sub-phases yet, so the whole-step sample is attributed to
/// `begin`; the split is planned (`docs/qa/telemetry-catalog.md` §3, §8.4).
#[cfg(feature = "telemetry")]
pub(crate) fn record_tick_duration(phase: &'static str, seconds: f64) {
    use opentelemetry::KeyValue;

    let meter = opentelemetry::global::meter("max_brh");
    let histogram = meter
        .f64_histogram(GAME_TICK_DURATION_SECONDS)
        .with_description("Wall time of one GameUniverse::tick call")
        .with_unit("s")
        .build();
    histogram.record(seconds, &[KeyValue::new("phase", phase)]);
}

/// Sets the `units_active` gauge for one team.
///
/// Re-derived from the unit lists at the end of every facade tick, so the
/// gauge reaches the expected value after spawn and returns to the baseline
/// after destruction (`docs/qa/telemetry-catalog.md` §6).
#[cfg(feature = "telemetry")]
pub(crate) fn record_units_active(team: TeamId, count: u64) {
    use opentelemetry::KeyValue;

    let meter = opentelemetry::global::meter("max_brh");
    let gauge = meter
        .u64_gauge(UNITS_ACTIVE)
        .with_description("Live units per team, re-derived at the end of a tick")
        .build();
    gauge.record(count, &[KeyValue::new("team", team_label(team))]);
}

/// Increments `commands_processed_total` for one applied or rejected command.
#[cfg(feature = "telemetry")]
pub(crate) fn record_command_processed(command_kind: &str, accepted: bool) {
    use opentelemetry::KeyValue;

    let meter = opentelemetry::global::meter("max_brh");
    let counter = meter
        .u64_counter(COMMANDS_PROCESSED_TOTAL)
        .with_description("Commands applied or rejected by the dispatcher")
        .build();
    counter.add(
        1,
        &[
            KeyValue::new("type", command_kind.to_owned()),
            KeyValue::new("accepted", accepted),
        ],
    );
}

/// Increments `ai_strategy_switches_total` when a team's strategy changes.
#[cfg(feature = "telemetry")]
pub(crate) fn record_strategy_switch(team: TeamId, from: AiStrategy, to: AiStrategy) {
    use opentelemetry::KeyValue;

    let meter = opentelemetry::global::meter("max_brh");
    let counter = meter
        .u64_counter(AI_STRATEGY_SWITCHES_TOTAL)
        .with_description("AiStrategy transitions (setup and later switches)")
        .build();
    counter.add(
        1,
        &[
            KeyValue::new("team", team_label(team)),
            KeyValue::new("from", strategy_label(from)),
            KeyValue::new("to", strategy_label(to)),
        ],
    );
}
