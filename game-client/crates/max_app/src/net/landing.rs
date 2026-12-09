//! Network start phases: pre-landing purchases and landing-site selection.
//!
//! # Oracle
//!
//! `GameManager_InitGame` (`game_manager.cpp:3056-3124`) runs
//! `GameManager_PlayerMissionSetup(team)` for every human team **before**
//! `GameManager_PopulateMapWithResources` and the landings: `CargoMenu`
//! (mobilization, `game_manager.cpp:1237-1310`), the landing point
//! (`GameManager_SelectSite`, `:1313`) and the packet-12 exchange of
//! `TeamMissionSupplies` (`Remote_SendNetPacket_12`, `remote.cpp:2226-2247`;
//! `Remote_SiteSelectMenu`, `:1663`). The port used to skip that whole phase in a
//! network match (`net/game.rs`: "a network game starts without
//! mobilization/landing phases"), so both players landed on the default cell with
//! the standard loadout.
//!
//! # Port
//!
//! Each client runs the start phases for its **own** team (the oracle runs them
//! for every human team in descending slot order and waits for the remote teams'
//! packet 12), sends the resulting packet 12 and collects the peers' records.
//! The merged [`Packet12MissionSupply`] array then goes into
//! [`crate::App::initialize_game_with_supplies`]: every client builds the same
//! deployments, so the generated world and the landing are identical.
//!
//! A headless client auto-confirms the default screens (`FrameSink` default); a
//! windowed one draws the real `CargoMenu`/landing screens and accepts the same
//! keys as the local start phases (`Enter` — done/confirm).
//!
//! # Difference: attribute upgrades
//!
//! Packet 12 carries the unit list and the upgrade **ledger**, not the upgraded
//! `UnitValues`. A network landing therefore applies the purchased loadout but not
//! the per-type attribute upgrades: both clients have no common source for the
//! upgraded values, so applying only the buyer's copy would desync the teams.

use super::*;

use crate::local::LocalSetup;
use crate::pregame::{PreGameFlow, PreGameStage};
use crate::setup::GameSetupForm;
use max_core::input::MissionSupplyEntry;

/// How long the start phases wait for a peer's packet 12.
///
/// The windowed host/guest may look at `CargoMenu` for a while; the wait starts
/// only after the local screens are confirmed, so this is the peer's remaining
/// time, not the whole phase.
pub(crate) const MISSION_SETUP_TIMEOUT: Duration = Duration::from_secs(600);

/// Confirms the default screens of a headless client (`FrameSink` without a UI).
///
/// The default `CargoMenu` loadout and the default landing point are exactly what
/// the pre-phase-less network match used, so a headless smoke keeps its world.
pub(crate) fn auto_confirm(flow: &mut PreGameFlow) {
    while !flow.finished() {
        match &mut flow.stage {
            PreGameStage::Mobilize(_) => flow.commit_mobilization(),
            PreGameStage::Landing(landing) => {
                landing.confirm();
                flow.commit_landing();
            }
            PreGameStage::Finished => break,
        }
    }
}

/// The local [`LocalSetup`] of a network start phase.
///
/// Only the local slot is `Player`: the start phases of a client are its own
/// team's (`phase_plan` iterates `human_teams`), and the peers' records arrive in
/// packet 12. The values that reach the world generation are the lobby settings,
/// so both clients agree on the seed, the planet and the starting deposit.
fn local_setup(lobby: &LobbyInfo, local_team: TeamId, config: &AppConfig) -> Option<LocalSetup> {
    let settings = lobby.settings.as_ref()?;
    let planet = planet_from_settings(settings).unwrap_or(config.planet);
    let kinds = team_kinds_from_nodes(lobby.player_node, &lobby.team_nodes);

    let mut setup = LocalSetup {
        player_name: config.player_name.clone(),
        world: i64::from(planet as u8),
        opponent: settings.ini_opponent.clamp(0, 5) as u8,
        timer: settings.ini_timer.clamp(0, i32::MAX) as u32,
        endturn: settings.ini_endturn.clamp(0, i32::MAX) as u32,
        play_mode: play_mode_from_settings(settings),
        start_gold: settings.ini_start_gold.max(0) as u32,
        raw: settings.ini_raw_resource.clamp(0, 2) as u8,
        fuel: settings.ini_fuel_resource.clamp(0, 2) as u8,
        gold: settings.ini_gold_resource.clamp(0, 2) as u8,
        derelicts: settings.ini_alien_derelicts.clamp(0, 2) as u8,
        victory_type: VictoryType::try_from(u8::try_from(settings.ini_victory_type).unwrap_or(0))
            .unwrap_or(VictoryType::Duration),
        victory_limit: settings.ini_victory_limit,
        team_types: kinds,
        team_clans: [max_core::enums::TeamClan::Random; PLAYER_TEAM_COUNT],
        seed: settings.rng_seed,
        ..LocalSetup::default()
    };

    if let Some(slot) = setup.team_types.get_mut(local_team.0 as usize) {
        *slot = TeamKind::Player;
    }

    Some(setup)
}

/// The local team's `TeamMissionSupplies` after the start phases.
fn local_supply(flow: &PreGameFlow, team: TeamId) -> Packet12MissionSupply {
    let index = team.0 as usize;
    let start_gold = flow.setup.start_gold.min(u32::from(u16::MAX)) as u16;
    let loadout = flow.setup.team_loadouts[index]
        .clone()
        .unwrap_or_else(|| max_core::deploy::DEFAULT_MISSION_LOADOUT.to_vec());
    let units = loadout
        .iter()
        .map(|supply| MissionSupplyEntry {
            unit_type: supply.unit_type,
            cargo: supply.cargo,
        })
        .collect();

    Packet12MissionSupply {
        team,
        round: 0,
        start_gold,
        team_gold: flow.setup.team_gold[index]
            .unwrap_or(flow.setup.start_gold)
            .min(u32::from(u16::MAX)) as u16,
        units,
        gold_spent_on_upgrades: flow.setup.team_gold_spent[index].unwrap_or(0),
        starting_position: flow.setup.start_positions[index]
            .unwrap_or_else(|| default_team_start(index)),
        proximity_alert_ack: 0,
    }
}

/// Runs the start phases of a network client and returns the supplies of every
/// playing team.
///
/// The local screens are driven through `sink` (`None` — auto-confirmed headless
/// run); the packet-12 exchange goes over the same [`HostIo`] the match uses.
pub(crate) async fn run_mission_setup<I: HostIo>(
    game: &mut App<NetworkDispatcher>,
    io: &mut I,
    lobby: &LobbyInfo,
    config: &AppConfig,
    sink: &mut Option<&mut dyn FrameSink>,
) -> Result<[Option<Packet12MissionSupply>; TEAM_SLOTS]> {
    let local_team = game.universe.dispatcher().local_team();
    let Some(settings) = lobby.settings.as_ref() else {
        // No world settings at all (a broken/failed lobby): the world stays empty
        // and the game loop still runs its barriers, exactly as before.
        return Ok(lobby.mission_supplies.clone());
    };
    let planet = planet_from_settings(settings).unwrap_or(config.planet);

    // The start screens draw the planet and the `CargoMenu` needs the asset set;
    // a headless run without game data keeps the empty pre-lobby world and the
    // phase falls back to the default point (the same world as before the fix).
    if let Err(error) = game.ensure_surface(planet) {
        tracing::warn!("mission-setup: game data are not available for {planet:?}: {error:#}");
    }

    let world_dir = crate::assets::resolved_world_dir(config);
    let mut flow = match local_setup(lobby, local_team, config) {
        Some(setup) => PreGameFlow::start(GameSetupForm::default(), setup, &world_dir),
        None => {
            return Ok(lobby.mission_supplies.clone());
        }
    };

    let mut last_stage = "";
    loop {
        let stage = flow.stage_label();
        if stage != last_stage {
            tracing::info!(
                "mission-setup: {} (team {}, local={})",
                stage,
                flow.current_team().map_or(local_team.0, |team| team.0),
                local_team.0
            );
            last_stage = stage;
        }

        if flow.finished() {
            break;
        }

        let alive = match sink.as_deref_mut() {
            Some(sink) => sink.mission_setup_frame(game, &mut flow),
            None => {
                auto_confirm(&mut flow);
                true
            }
        };

        if !alive {
            bail!("mission-setup: the window was closed during the start phases");
        }

        if flow.finished() {
            break;
        }

        tokio::time::sleep(FRAME_INTERVAL).await;
    }

    let local = local_supply(&flow, local_team);
    let mut supplies = lobby.mission_supplies.clone();
    supplies[local_team.0 as usize] = Some(local.clone());
    tracing::info!(
        "mission-setup: supplies sent (team {}, {} units, gold {}, site {},{}); units={}",
        local_team.0,
        local.units.len(),
        local.team_gold,
        local.starting_position.x,
        local.starting_position.y,
        local
            .units
            .iter()
            .map(|entry| format!("{:?}:{}", entry.unit_type, entry.cargo))
            .collect::<Vec<_>>()
            .join(",")
    );
    io.send_packet_untracked(Packet::Command(Command::MissionSupply(local)))
        .await
        .context("mission-setup: sending packet 12")?;

    let kinds = team_kinds_from_nodes(lobby.player_node, &lobby.team_nodes);
    let expected: Vec<usize> = (0..PLAYER_TEAM_COUNT)
        .filter(|&team| {
            kinds[team] == TeamKind::Remote
                && supplies.get(team).is_some_and(|supply| supply.is_none())
        })
        .collect();
    let deadline = Instant::now() + MISSION_SETUP_TIMEOUT;

    while expected
        .iter()
        .any(|&team| supplies.get(team).is_some_and(Option::is_none))
    {
        if Instant::now() >= deadline {
            let missing: Vec<usize> = expected
                .iter()
                .copied()
                .filter(|&team| supplies.get(team).is_some_and(Option::is_none))
                .collect();
            bail!(
                "mission-setup: no packet 12 from the peer teams {missing:?} in {MISSION_SETUP_TIMEOUT:?}"
            );
        }

        match io
            .next_io_event(Duration::from_millis(50))
            .await
            .context("mission-setup: waiting for packet 12")?
        {
            IoEvent::Packet(Packet::Command(Command::MissionSupply(supply))) => {
                let index = supply.team.0 as usize;
                if index >= PLAYER_TEAM_COUNT {
                    tracing::warn!(
                        "mission-setup: packet 12 of an invalid team {} ignored",
                        supply.team.0
                    );
                } else if kinds[index] == TeamKind::None {
                    tracing::warn!(
                        "mission-setup: packet 12 of the empty slot {} ignored",
                        supply.team.0
                    );
                } else {
                    tracing::info!(
                        "mission-setup: supplies of team {} received ({} units, site {},{} )",
                        supply.team.0,
                        supply.units.len(),
                        supply.starting_position.x,
                        supply.starting_position.y
                    );
                    supplies[index] = Some(supply);
                }
            }
            IoEvent::Packet(packet) => {
                tracing::debug!("mission-setup: packet {packet:?} ignored");
            }
            IoEvent::Disconnected | IoEvent::HostTimeout => match io.on_disconnect().await? {
                DisconnectOutcome::Restored { .. } => {}
                DisconnectOutcome::Exhausted { .. }
                | DisconnectOutcome::Disabled
                | DisconnectOutcome::Ignored => {
                    bail!("mission-setup: the transport was lost before the landing");
                }
            },
            IoEvent::Closed => bail!("mission-setup: the session closed before the landing"),
            IoEvent::HandshakeRejected {
                reason,
                reason_text,
            } => bail!("mission-setup: handshake rejected: {reason:?} ({reason_text})"),
            IoEvent::Malformed { error } => {
                tracing::warn!("mission-setup: malformed packet: {error}");
            }
            IoEvent::Idle
            | IoEvent::HandshakeOk
            | IoEvent::BarrierDue { .. }
            | IoEvent::BarrierTimeout
            | IoEvent::Control
            | IoEvent::PeerReconnected
            | IoEvent::Heartbeat { .. }
            | IoEvent::TeamEliminated(_) => {}
        }
    }

    for team in 0..PLAYER_TEAM_COUNT {
        if kinds[team] == TeamKind::None {
            continue;
        }

        if supplies.get(team).is_some_and(Option::is_none) {
            bail!("mission-setup: team {team} has no landing supplies");
        }
    }

    let site = supplies[local_team.0 as usize]
        .as_ref()
        .map(|supply| (supply.starting_position.x, supply.starting_position.y));
    tracing::info!(
        "mission-setup: landing supplies ready ({} teams, local site {site:?})",
        supplies.iter().filter(|supply| supply.is_some()).count()
    );

    Ok(supplies)
}

/// The one entry point of a network client after the lobby: start phases, world,
/// game loop.
///
/// Both the host (`crate::host::run_host_game_with_sink`) and a guest
/// (`run_network_with_sink`) call this function, so the landing phase cannot be
/// skipped on one side only.
pub(crate) async fn run_client_session<I: HostIo>(
    game: &mut App<NetworkDispatcher>,
    io: &mut I,
    lobby: &LobbyInfo,
    config: &AppConfig,
    options: &NetworkOptions,
    sink: &mut Option<&mut dyn FrameSink>,
) -> Result<GameLoopStats> {
    let supplies = run_mission_setup(game, io, lobby, config, sink).await?;
    game.initialize_game_with_supplies(lobby, supplies);

    game.run_game_loop(io, options, sink).await
}
