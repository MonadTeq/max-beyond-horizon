//! Unit tests of the local driver glue ([`crate::drivers`]).
//!
//! The end-to-end behaviour of a driver-led local match (turn machine, phase
//! machine, order channel) is asserted in `max_app/tests/local_driver_slot.rs`;
//! here the glue itself is pinned: the id registry, the install report, the fairness
//! decision and the setup validation.

use max_core::game::SlotDriver;
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;

use crate::local::{LocalSetup, LOCAL_TEAM_COUNT};

use super::{
    driver_by_id, driver_label, install_local_drivers, install_local_drivers_with,
    installation_log_line, observation_for, refusal_log_line,
};
use max_drivers::{DriverHost, ScriptedDriver, BT_DRIVER_ID, SCRIPTED_DRIVER_ID};

fn setup_with_driver(slot: usize) -> LocalSetup {
    let mut setup = LocalSetup::default();

    if slot < LOCAL_TEAM_COUNT {
        setup.team_types[slot] = TeamKind::Computer;
        setup
            .team_drivers
            .iter_mut()
            .for_each(|driver| *driver = None);
        setup.set_team_driver(
            TeamId(slot as u8),
            Some(max_drivers::DriverId::new(SCRIPTED_DRIVER_ID)),
        );
    }

    setup
}

fn world() -> GameUniverse {
    GameUniverse::with_setup(
        max_core::map::Map::new(),
        [
            TeamKind::Player,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
    )
}

#[test]
fn the_registry_knows_the_reference_drivers() {
    let known = max_drivers::DriverId::new(SCRIPTED_DRIVER_ID);

    assert!(driver_by_id(&known).is_some());
    assert_eq!(driver_label(&known), "scripted demo");

    // Cycles 1–6 (`scripted-ai-training.md`): the training tree is a driver like any
    // other — the host still sees only the synchronous trait. Cycle 6 installs the
    // **fair** form, so the slot is playable in a release build (gate G5).
    let reference = max_drivers::DriverId::new(BT_DRIVER_ID);
    let driver = driver_by_id(&reference).expect("the training driver ships");

    assert_eq!(driver.manifest().id.as_str(), BT_DRIVER_ID);
    assert_eq!(driver.manifest().fairness, max_drivers::Fairness::Fair);
    assert_eq!(driver_label(&reference), "bt-tree training");

    // F2: an `llm.<model>` id names the adapter; the slot settings come from the
    // `SlotProviders` document at install time (`driver_by_id` only proves the id).
    let llm = max_drivers::DriverId::new("llm.deepseek-chat");
    assert!(driver_by_id(&llm).is_some());
    assert_eq!(driver_label(&llm), "LLM deepseek-chat");

    let unknown = max_drivers::DriverId::new("wasm.not-shipped-yet");
    assert!(driver_by_id(&unknown).is_none());
    assert_eq!(driver_label(&unknown), "unknown driver");
}

#[test]
fn the_reference_driver_installs_through_the_local_host() {
    let mut universe = world();
    let mut host = DriverHost::new();
    let mut setup = setup_with_driver(1);
    setup.set_team_driver(
        TeamId::GREEN,
        Some(max_drivers::DriverId::new(BT_DRIVER_ID)),
    );

    let report = install_local_drivers(&mut universe, &mut host, &setup);

    assert_eq!(report.len(), 1);
    assert!(
        report[0].1.is_ok(),
        "the reference driver installs: {report:?}"
    );
    assert!(host.has_driver(TeamId::GREEN));
    assert_eq!(
        universe.snapshot().slot_driver(TeamId::GREEN),
        SlotDriver::External
    );

    // The driver's own generator is seeded from the match seed (§4.6.6), not from the
    // simulation.
    let config = host.config(TeamId::GREEN).expect("the configuration");
    assert_eq!(config.match_seed, setup.seed);
}

#[test]
fn the_bt_tree_slot_receives_the_configured_profile() {
    let mut universe = world();
    let mut host = DriverHost::new();
    let mut setup = setup_with_driver(1);
    setup.set_team_driver(
        TeamId::GREEN,
        Some(max_drivers::DriverId::new(BT_DRIVER_ID)),
    );

    let profile = max_drivers::StrategyProfile::for_strategy(max_core::enums::AiStrategy::Air);
    let report = install_local_drivers_with(
        &mut universe,
        &mut host,
        &setup,
        None,
        None,
        crate::settings::BtTreeSettings::with_profile(profile),
    );

    assert_eq!(report.len(), 1);
    assert!(report[0].1.is_ok(), "the fair training driver installs");
    assert_eq!(
        host.config(TeamId::GREEN)
            .expect("the configuration")
            .settings,
        profile.settings(),
        "the strategy of the menu (and settings.jsonc) reaches the driver"
    );
    assert_eq!(
        host.manifest(TeamId::GREEN).expect("the manifest").fairness,
        max_drivers::Fairness::Fair,
        "the slot is installed under the honest manifest"
    );
}

/// `analysis/glow-clan-landing.md` §2: a `bt-tree` slot **without** an explicit
/// strategy plays the profile its clan implies — the oracle's `RANDOM` branch
/// (`aiplayer.cpp:2249-2275`). `The Chosen` is an air clan, so the slot gets the
/// `Air` settings (and with them `AIRPLT` and the avionics weights), not the
/// `CombinedArms` default.
#[test]
fn the_bt_tree_slot_derives_its_profile_from_the_clan() {
    let mut universe = world();
    let mut host = DriverHost::new();
    let mut setup = setup_with_driver(1);
    setup.set_team_driver(
        TeamId::GREEN,
        Some(max_drivers::DriverId::new(BT_DRIVER_ID)),
    );
    setup.team_clans[1] = max_core::enums::TeamClan::TheChosen;

    let report = install_local_drivers_with(
        &mut universe,
        &mut host,
        &setup,
        None,
        None,
        crate::settings::BtTreeSettings::default(),
    );

    assert_eq!(report.len(), 1);
    assert!(report[0].1.is_ok(), "the fair training driver installs");

    let expected = max_drivers::StrategyProfile::for_clan(max_core::enums::TeamClan::TheChosen);

    assert_eq!(expected.strategy, max_core::enums::AiStrategy::Air);
    assert_eq!(
        host.config(TeamId::GREEN)
            .expect("the configuration")
            .settings,
        expected.settings(),
        "without an explicit strategy the clan of the slot selects the profile"
    );

    // The explicit strategy still wins the clan, exactly as the oracle's menu
    // setting overrides the clan-derived strategy.
    let mut explicit_universe = world();
    let mut explicit_host = DriverHost::new();
    let explicit =
        max_drivers::StrategyProfile::for_strategy(max_core::enums::AiStrategy::TankHorde);
    let report = install_local_drivers_with(
        &mut explicit_universe,
        &mut explicit_host,
        &setup,
        None,
        None,
        crate::settings::BtTreeSettings::with_profile(explicit),
    );

    assert_eq!(report.len(), 1);
    assert_eq!(
        explicit_host
            .config(TeamId::GREEN)
            .expect("the configuration")
            .settings,
        explicit.settings(),
        "an explicit strategy always wins the clan"
    );
}

#[test]
fn installing_a_driver_marks_the_slot_external() {
    let mut universe = world();
    let mut host = DriverHost::new();
    let setup = setup_with_driver(1);

    let report = install_local_drivers(&mut universe, &mut host, &setup);

    assert_eq!(report.len(), 1);
    assert!(report[0].1.is_ok(), "the scripted demo installs");
    assert_eq!(
        universe.snapshot().slot_driver(TeamId::GREEN),
        SlotDriver::External
    );
    assert!(host.has_driver(TeamId::GREEN));
    // The other slots stay with the port's own AI (gate G1).
    assert_eq!(
        universe.snapshot().slot_driver(TeamId::RED),
        SlotDriver::Builtin
    );
    assert!(!host.has_driver(TeamId::RED));
}

#[test]
fn an_unknown_driver_leaves_the_slot_to_the_builtin_ai() {
    let mut universe = world();
    let mut host = DriverHost::new();
    let mut setup = setup_with_driver(1);
    let unknown = max_drivers::DriverId::new("plugin.does-not-exist");
    setup.set_team_driver(TeamId::GREEN, Some(unknown.clone()));

    let report = install_local_drivers(&mut universe, &mut host, &setup);

    assert_eq!(report.len(), 1);
    assert!(report[0].1.is_err());
    assert!(!host.has_driver(TeamId::GREEN));
    assert_eq!(
        universe.snapshot().slot_driver(TeamId::GREEN),
        SlotDriver::Builtin
    );

    let line = refusal_log_line(TeamId::GREEN, &unknown, &report[0].1.clone().unwrap_err());
    assert!(line.contains("built-in AI"), "got {line}");
}

#[test]
fn the_setup_rejects_a_driver_on_a_human_slot() {
    let mut setup = LocalSetup::default();
    setup.set_team_driver(
        TeamId::RED,
        Some(max_drivers::DriverId::new(SCRIPTED_DRIVER_ID)),
    );

    let error = setup.validate().expect_err("a human slot has no driver");

    assert!(error.contains("computer slot"), "got {error}");
}

#[test]
fn the_setup_rejects_an_unknown_driver() {
    let mut setup = LocalSetup::default();
    setup.set_team_driver(
        TeamId::GREEN,
        Some(max_drivers::DriverId::new("plugin.nope")),
    );

    let error = setup
        .validate()
        .expect_err("an unknown driver is a setup error");

    assert!(error.contains("unknown driver"), "got {error}");
}

#[test]
fn a_computer_slot_with_the_scripted_demo_validates() {
    let setup = setup_with_driver(1);

    assert_eq!(setup.validate(), Ok(()));
}

#[test]
fn the_installation_log_lists_the_drivers() {
    let setup = setup_with_driver(1);
    let line = installation_log_line(&setup).expect("drivers are configured");

    assert!(line.starts_with("Drivers:"), "got {line}");
    assert!(line.contains("scripted demo"), "got {line}");
}

#[test]
fn a_fair_driver_observes_through_the_fog_of_war() {
    let mut host = DriverHost::new();
    host.install(
        TeamId::GREEN,
        Box::new(ScriptedDriver::new()),
        max_drivers::DriverConfig::for_slot(TeamId::GREEN),
    )
    .expect("install");

    assert_eq!(
        observation_for(&host, TeamId::GREEN),
        max_core::observer::Visibility::FogOfWar,
        "a fair driver never gets the unfair observation (N5)"
    );
}
