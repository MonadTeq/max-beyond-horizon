//! The local host of player drivers — the modular-AI injection layer in a match.
//!
//! Design: `docs/architecture/ai-plugin-design.md` §3.2 (the layers),
//! §4.3–4.5 (turn shape, timeouts, fallback) and §6.3 (`LocalSetup::team_drivers`).
//!
//! What lives here and what does not:
//!
//! * `max_drivers` owns the contract, the ownership filter, the host and the
//!   drivers themselves;
//! * `max_core` owns the engine seam (`SlotDriver`, `TurnEvent::Driver`) and the
//!   observation (`PlayerView`);
//! * this module is the **application glue**: it builds a driver from an id, installs
//!   it for a slot, and turns one frame of a driver-led turn into app actions —
//!   orders into the same queue the human's menu fills (`hud.pending` →
//!   `flush_orders` → `apply_now`), and the turn close through the ordinary local
//!   machine (`end_local_turn`).
//!
//! The driver's orders therefore travel the **same channel** as the human's
//! (owner decision on the hybrid, §9.5 variant (c) light): the port's own AI is not
//! migrated and not touched (gate G1).

use std::sync::Arc;

use max_ai_llm::{HttpTransport, LlmDriver, SlotProviders};
use max_core::enums::Opponent;
use max_core::game::SlotDriver;
use max_core::observer::{PlayerView, Visibility};
use max_core::team::TeamId;
use max_core::universe::LocalDispatcher;
use max_drivers::{
    DriverConfig, DriverError, DriverHost, DriverId, DriverTurnOutcome, PlayerDriver,
    ScriptedDriver, BT_DRIVER_ID, SCRIPTED_DRIVER_ID,
};

use crate::local::{LocalSetup, LOCAL_TEAM_COUNT};

/// Builds a driver by its id, or `None` when this build does not know it.
///
/// Phase F1 ships the deterministic scripted demo; phase F2 adds the reference
/// behavior tree and the LLM adapter. An `llm.*` id needs the slot's
/// [`SlotProviders`] document to build a configured driver, so
/// [`install_local_drivers_with`] resolves it; this constructor stays for callers
/// that only need to know whether the id names a known adapter (`LocalSetup::validate`).
pub fn driver_by_id(id: &DriverId) -> Option<Box<dyn PlayerDriver>> {
    driver_by_id_with_mode(id, max_drivers::ThreadMode::Threaded)
}

/// [`driver_by_id`] with an explicit execution mode of the event-driven adapters.
///
/// Only `bt-tree` is affected: the scripted demo and the LLM adapters do not use
/// the event adapter. The QA/golden lane installs the inline form.
pub fn driver_by_id_with_mode(
    id: &DriverId,
    thread_mode: max_drivers::ThreadMode,
) -> Option<Box<dyn PlayerDriver>> {
    match id.as_str() {
        SCRIPTED_DRIVER_ID => Some(Box::new(ScriptedDriver::new())),
        // Cycles 1–6 (`scripted-ai-training.md`): the **fair** training tree. The
        // honest manifest (`Fairness::Fair`) is what makes the `bt-tree` slot
        // playable in a release build (gate G5); the strategy profile arrives
        // through `DriverConfig::settings` at install time.
        BT_DRIVER_ID => Some(Box::new(max_drivers::fair_training_driver_with_mode(
            thread_mode,
        ))),
        // An LLM id is resolved against the slot document at install time; the bare
        // adapter still parses `DriverConfig::settings` in `configure` (defaults).
        id if crate::llm::is_llm_driver(&DriverId::new(id)) => Some(Box::new(LlmDriver::new())),
        _ => None,
    }
}

/// Whether this build knows the driver id (the validation half of [`driver_by_id`]).
pub fn driver_id_known(id: &DriverId) -> bool {
    matches!(id.as_str(), SCRIPTED_DRIVER_ID | BT_DRIVER_ID) || crate::llm::is_llm_driver(id)
}

/// Human-readable name of a driver for the HUD/status line.
pub fn driver_label(id: &DriverId) -> String {
    match id.as_str() {
        SCRIPTED_DRIVER_ID => "scripted demo".to_string(),
        BT_DRIVER_ID => "bt-tree training".to_string(),
        _ if crate::llm::is_llm_driver(id) => {
            format!("LLM {}", crate::llm::model_label(None, id))
        }
        _ => "unknown driver".to_string(),
    }
}

/// The observation mode of a driver: fog of war unless the build carries the
/// dev-only unfair mode **and** the driver's manifest asks for it.
pub fn observation_for(host: &DriverHost, team: TeamId) -> Visibility {
    match host.manifest(team) {
        Some(manifest) if manifest.fairness == max_drivers::Fairness::Unfair => Visibility::Full,
        _ => Visibility::FogOfWar,
    }
}

/// Builds and installs the drivers of a local match, and marks their slots as
/// `SlotDriver::External` in the universe.
///
/// Runs once, at match start (install channel, not the command channel). Slots
/// without a driver — and every slot whose driver is refused — stay with the port's
/// own AI (`SlotDriver::Builtin`, the default), so a refused plugin never breaks the
/// match.
pub fn install_local_drivers<D>(
    universe: &mut max_core::universe::GameUniverse<D>,
    host: &mut DriverHost,
    setup: &LocalSetup,
) -> Vec<(TeamId, Result<(), DriverError>)>
where
    D: max_core::universe::Dispatcher,
{
    install_local_drivers_with(universe, host, setup, None, None)
}

/// [`install_local_drivers`] with the match-level LLM document and an optional
/// transport.
///
/// * `providers` — the `llm` section of `settings.jsonc` (N11). An `llm.<model>` id is
///   resolved to its slot settings here; a model the document no longer offers is
///   refused, and the slot keeps the port's own AI (the visible fallback of §6.2).
/// * `transport` — the HTTP transport of the LLM adapters. `None` — the built-in TCP
///   transport (HTTP always, HTTPS with the `tls` feature). Tests inject a mock, so a
///   whole local match runs without a provider.
///
/// A `bt-tree` slot receives the match **difficulty** as its driver settings
/// (`StrategySettings::slot_settings`): the strategic layer starts from the
/// difficulty-gated map analysis, not from `settings.jsonc` or the slot clan, and then
/// re-evaluates the same analysis during the match (`docs/ai/
/// bt-tree-difficulty-strategy-oracle.md` §2).
pub fn install_local_drivers_with<D>(
    universe: &mut max_core::universe::GameUniverse<D>,
    host: &mut DriverHost,
    setup: &LocalSetup,
    providers: Option<&SlotProviders>,
    transport: Option<Arc<dyn HttpTransport>>,
) -> Vec<(TeamId, Result<(), DriverError>)>
where
    D: max_core::universe::Dispatcher,
{
    install_local_drivers_with_mode(
        universe,
        host,
        setup,
        providers,
        transport,
        max_drivers::ThreadMode::Threaded,
    )
}

/// [`install_local_drivers_with`] with an explicit execution mode of the
/// event-driven adapters.
///
/// The QA/golden lane installs [`max_drivers::ThreadMode::Inline`], so the
/// `bt-tree` engine ticks synchronously inside `poll` and the frames do not depend
/// on the scheduling of the driver thread.
pub fn install_local_drivers_with_mode<D>(
    universe: &mut max_core::universe::GameUniverse<D>,
    host: &mut DriverHost,
    setup: &LocalSetup,
    providers: Option<&SlotProviders>,
    transport: Option<Arc<dyn HttpTransport>>,
    thread_mode: max_drivers::ThreadMode,
) -> Vec<(TeamId, Result<(), DriverError>)>
where
    D: max_core::universe::Dispatcher,
{
    let mut report = Vec::new();

    for index in 0..LOCAL_TEAM_COUNT {
        let team = TeamId(index as u8);
        let Some(id) = setup.team_drivers[index].clone() else {
            continue;
        };

        let driver = if setup.qa_all_ai && id.as_str() == BT_DRIVER_ID {
            qa_full_visibility_driver(team, thread_mode)
        } else if crate::llm::is_llm_driver(&id) {
            let Some(providers) = providers else {
                report.push((
                    team,
                    Err(DriverError::Rejected(format!(
                        "driver {id} needs the `llm` section of settings.jsonc"
                    ))),
                ));
                continue;
            };

            let Some(settings) = crate::llm::settings_for_driver_id(providers, &id, team) else {
                report.push((
                    team,
                    Err(DriverError::Rejected(format!(
                        "driver {id} names a model the `llm` section does not configure"
                    ))),
                ));
                continue;
            };

            // One driver per slot: the manifest id carries the slot suffix, so two
            // slots may play the same model (the host refuses duplicate ids, §6.2).
            let driver_id = max_ai_llm::slot_driver_id(&settings.provider.model, team);

            match &transport {
                Some(transport) => Box::new(LlmDriver::with_transport(
                    settings,
                    Arc::clone(transport),
                    driver_id,
                )) as Box<dyn PlayerDriver>,
                None => Box::new(LlmDriver::with_settings_for_slot(settings, team)),
            }
        } else {
            let Some(driver) = driver_by_id_with_mode(&id, thread_mode) else {
                report.push((
                    team,
                    Err(DriverError::Rejected(format!("unknown driver {id}"))),
                ));
                continue;
            };

            driver
        };

        let mut config = DriverConfig::for_slot(team);
        config.team_name = setup.display_name(team);
        // The driver's own generator is seeded by the host from the match seed
        // (`ai-plugin-design.md` §4.6.6) — never from the simulation's RNG.
        config.match_seed = setup.seed;

        // The training tree's starting posture is the match difficulty's: the layer
        // reads `opponent` from this text and applies the oracle's score gates
        // (`aiplayer.cpp:3765-3880`, CG-4 closed). The driver runs the layer for the
        // whole match and may switch the posture from the same analysis.
        if id.as_str() == BT_DRIVER_ID {
            let opponent = Opponent::try_from(setup.opponent).unwrap_or(Opponent::Average);

            config = config.with_settings(max_drivers::StrategySettings::slot_settings(opponent));
        }

        match host.install(team, driver, config) {
            Ok(()) => {
                // Engine seam: the slot is led from outside (`ai-plugin-design.md`
                // §3.3) — no `Ai_BeginTurn`, `TurnEvent::Driver` instead.
                universe.set_slot_driver(team, SlotDriver::External);
                report.push((team, Ok(())));
            }
            Err(error) => report.push((team, Err(error))),
        }
    }

    report
}

/// QA all-AI: a training-tree driver with a slot-unique manifest id and the dev
/// full-observation manifest.
///
/// Two `bt-tree` slots cannot share the shipped manifest id — the host refuses the
/// duplicate — and the fair manifest would keep both drivers on the fog-of-war
/// projection. The all-AI observation lane pins `Visibility::Full` for both drivers
/// with the unfair [`max_drivers::training_manifest`] and derives the id from the
/// slot, so both slots install. The engine itself is the same training tree.
fn qa_full_visibility_driver(
    team: TeamId,
    thread_mode: max_drivers::ThreadMode,
) -> Box<dyn PlayerDriver> {
    let mut manifest = max_drivers::training_manifest();
    manifest.id = format!(
        "{BT_DRIVER_ID}.{}",
        crate::hud::team_name(team).to_ascii_lowercase()
    );

    let mut settings = max_drivers::EventDriverSettings::default();
    if thread_mode == max_drivers::ThreadMode::Inline {
        settings = settings.inline();
    }
    // The QA observation runs the engine inline in a debug build with the full world
    // in view; a full tick can exceed the 250 ms production watchdog. A generous
    // window keeps the observation deterministic (no spurious built-in fallback).
    settings = settings.with_watchdog(std::time::Duration::from_secs(10));

    Box::new(
        max_drivers::EventDriverHost::new(max_drivers::BtDriver::training(), manifest)
            .with_settings(settings),
    )
}

/// One frame of a driver-led turn: what the application has to do with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DriverTurnStep {
    /// The turn is over: the caller closes it (`App::local_close_turn`).
    pub close_turn: bool,
    /// The driver must be replaced by the port's own AI **for this turn**: the
    /// caller runs `Ai_BeginTurn` and hands the slot back to the built-in path
    /// ([`TurnEvent::Computer`] handling).
    pub builtin_for_turn: bool,
    /// The slot is retired to the built-in AI for the rest of the match: the caller
    /// switches `SlotDriver` back to `Builtin`.
    pub builtin_for_match: bool,
}

impl DriverTurnStep {
    /// Nothing to do: keep polling on the next frame.
    pub const CONTINUE: Self = Self {
        close_turn: false,
        builtin_for_turn: false,
        builtin_for_match: false,
    };
}

/// Polls `team`'s driver once and fills the HUD order queue with its commands.
///
/// The orders go to [`crate::hud::HudState::pending`] — the very queue the human's
/// menus fill — so they are applied by `flush_orders` through the ordinary immediate
/// command channel, exactly like a click (hybrid light, §9.5).
pub fn poll_driver_turn<D>(app: &mut crate::App<D>, team: TeamId) -> DriverTurnStep
where
    D: max_core::universe::Dispatcher,
{
    let visibility = observation_for(&app.driver_host, team);
    let universe = &app.universe;

    let view = match PlayerView::observe(universe.snapshot(), team, visibility) {
        Ok(view) => view,
        Err(_) => {
            // The observation cannot be built (an unknown/unplayable slot): treat it
            // as "no driver", the caller keeps the built-in path.
            return DriverTurnStep {
                close_turn: true,
                ..DriverTurnStep::CONTINUE
            };
        }
    };

    let report = app.driver_host.poll_turn(team, &view, universe.snapshot());

    // QA all-AI observation: record the accepted commands and the driver's diagnostic
    // lines with their turn/slot before they enter the ordinary command channel.
    if app.qa_driver_trace.is_some() {
        let turn = app.state_ref().turn_counter();
        let fallback = matches!(
            report.outcome,
            DriverTurnOutcome::FallbackTurn | DriverTurnOutcome::FallbackMatch
        );
        let failure = if fallback {
            match app.driver_host.status(team) {
                Some(max_drivers::DriverStatus::Failed { message }) => Some(message),
                _ => None,
            }
        } else {
            None
        };

        if let Some(trace) = app.qa_driver_trace.as_mut() {
            for command in &report.orders {
                trace.orders.push(crate::qa::trace::DriverOrder {
                    turn,
                    team,
                    command: command.clone(),
                });
            }

            for line in &report.strategy_log {
                trace.notes.push(crate::qa::trace::DriverNote {
                    turn,
                    team,
                    text: line.clone(),
                });
            }

            if fallback {
                trace.notes.push(crate::qa::trace::DriverNote {
                    turn,
                    team,
                    text: match failure {
                        Some(message) => format!("driver fallback to the built-in AI: {message}"),
                        None => "driver fallback to the built-in AI".to_string(),
                    },
                });
            }
        }
    }

    // The driver's orders enter the very queue a menu click fills: the same channel,
    // the same `flush_orders` → `apply_now` path (hybrid light, §9.5).
    app.hud.pending.extend(report.orders);

    // The strategic layer's canonical switch/override lines are diagnostics of the driver
    // (owner decision 2026-12-06: every switch is visible in the HUD log,
    // `docs/ai/strategic-layer-risks.md` §4); the driver drains each line once.
    for line in &report.strategy_log {
        app.hud.push_strategy_line(line);
    }

    // The model's reasoning is diagnostics, not an order (owner decision 2026-12-02):
    // it is not a `Command` and not a chat line, so it goes to the log as its own
    // "AI thinking" entry. The adapter fills `reasoning` only when the slot enables
    // `show_reasoning`, which is where the visibility of the line comes from.
    if report.outcome == DriverTurnOutcome::EndTurn {
        if let Some(trace) = app
            .driver_host
            .report(team)
            .and_then(|driver_report| driver_report.reasoning)
        {
            let turn = app.state_ref().turn_counter();

            app.hud.push_ai_thinking(team, turn, &trace);
        }
    }

    match report.outcome {
        DriverTurnOutcome::Continue => DriverTurnStep::CONTINUE,
        DriverTurnOutcome::EndTurn | DriverTurnOutcome::NoDriver => DriverTurnStep {
            close_turn: true,
            ..DriverTurnStep::CONTINUE
        },
        DriverTurnOutcome::FallbackTurn => DriverTurnStep {
            close_turn: false,
            builtin_for_turn: true,
            builtin_for_match: false,
        },
        DriverTurnOutcome::FallbackMatch => DriverTurnStep {
            close_turn: false,
            builtin_for_turn: true,
            builtin_for_match: true,
        },
    }
}

/// Starts `team`'s driver turn: a fresh observation and `DriverPhase::TurnStart`.
pub fn begin_driver_turn<D>(app: &mut crate::App<D>, team: TeamId)
where
    D: max_core::universe::Dispatcher,
{
    let visibility = observation_for(&app.driver_host, team);
    let Ok(view) = PlayerView::observe(app.universe.snapshot(), team, visibility) else {
        return;
    };

    app.driver_host.begin_turn(team, &view);
}

/// Closes `team`'s driver turn (`DriverPhase::TurnEnd`) before the machine moves on.
pub fn end_driver_turn<D>(app: &mut crate::App<D>, team: TeamId)
where
    D: max_core::universe::Dispatcher,
{
    let visibility = observation_for(&app.driver_host, team);
    let Ok(view) = PlayerView::observe(app.universe.snapshot(), team, visibility) else {
        return;
    };

    app.driver_host.end_turn(team, &view);
}

/// Log line of a driver-led turn start (the port's chrome line for the driver; the
/// oracle's own line names only the team).
pub fn turn_log_line(host: &DriverHost, team: TeamId, team_name: &str) -> String {
    match host.manifest(team) {
        Some(manifest) => format!("Turn: {team_name} — {} ({})", manifest.name, manifest.id),
        None => format!("Turn: {team_name} (driver)"),
    }
}

/// The HUD line that reports a refused driver (`ai-plugin-design.md` §4.5: a
/// fallback/refusal is a visible event).
pub fn refusal_log_line(team: TeamId, driver: &DriverId, error: &DriverError) -> String {
    format!(
        "{team:?}: driver {} unavailable ({error}) — built-in AI leads the slot",
        driver.as_str()
    )
}

/// The match-start report of the installed drivers (HUD log/QA).
pub fn installation_log_line(setup: &LocalSetup) -> Option<String> {
    let drivers = setup.drivers();

    if drivers.is_empty() {
        return None;
    }

    let list = drivers
        .iter()
        .map(|(team, id)| format!("{team:?}={}", driver_label(id)))
        .collect::<Vec<_>>()
        .join(", ");

    Some(format!("Drivers: {list}"))
}

/// The local dispatcher type this module is used with (documentation anchor).
pub type LocalUniverse = max_core::universe::GameUniverse<LocalDispatcher>;

#[cfg(test)]
#[path = "drivers_tests.rs"]
mod tests;
