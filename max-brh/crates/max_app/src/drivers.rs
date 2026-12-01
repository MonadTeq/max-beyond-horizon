//! The local host of player drivers — the modular-AI injection layer in a match.
//!
//! Design: `max-brh-docs/architecture/ai-plugin-design.md` §3.2 (the layers),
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
/// Phase Ф1 ships exactly one external driver — the deterministic scripted demo. An
/// unknown id is a configuration error (`LocalSetup::validate`); the match then keeps
/// the port's own AI for that slot, which is the design's "fallback to builtin on an
/// incompatible plugin" (§6.2).
pub fn driver_by_id(id: &DriverId) -> Option<Box<dyn PlayerDriver>> {
    match id.as_str() {
        SCRIPTED_DRIVER_ID => Some(Box::new(ScriptedDriver::new())),
        // Phase Ф2 (`ai-plugin-design.md` §4.6.8): the reference behavior-tree driver,
        // threaded adapter included. The host stays synchronous — it only sees the trait.
        BT_DRIVER_ID => Some(Box::new(max_drivers::reference_driver())),
        _ => None,
    }
}

/// Human-readable name of a driver for the HUD/status line.
pub fn driver_label(id: &DriverId) -> &'static str {
    match id.as_str() {
        SCRIPTED_DRIVER_ID => "scripted demo",
        BT_DRIVER_ID => "behavior tree (reference)",
        _ => "unknown driver",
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
    let mut report = Vec::new();

    for index in 0..LOCAL_TEAM_COUNT {
        let team = TeamId(index as u8);
        let Some(id) = setup.team_drivers[index].clone() else {
            continue;
        };

        let Some(driver) = driver_by_id(&id) else {
            report.push((
                team,
                Err(DriverError::Rejected(format!("unknown driver {id}"))),
            ));
            continue;
        };

        let mut config = DriverConfig::for_slot(team);
        config.team_name = setup.display_name(team);
        // The driver's own generator is seeded by the host from the match seed
        // (`ai-plugin-design.md` §4.6.6) — never from the simulation's RNG.
        config.match_seed = setup.seed;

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

    // The driver's orders enter the very queue a menu click fills: the same channel,
    // the same `flush_orders` → `apply_now` path (hybrid light, §9.5).
    app.hud.pending.extend(report.orders);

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
