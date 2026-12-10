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
//! A headless client auto-confirms the default screens (`SessionFrame` default); a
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

/// Transport poll of one start-phase frame.
///
/// The phase owns its own loop (the screens are not the session loop), so it has to
/// poll the transport itself: a peer that confirmed its site earlier is applied on
/// the frame the packet arrives, not after the local screens close. The budget
/// leaves the frame time for drawing.
const MISSION_SETUP_POLL: Duration = Duration::from_millis(2);

/// Liveness period of a client that waits for a peer's packet 12.
///
/// The phase keeps drawing while it waits; one line per second proves it in the log.
/// `build/net-ui.ps1` fails a run whose start phase stops drawing: that is the
/// "everything hung at the landing site" report (a frozen window, no input, no
/// transport poll).
const MISSION_SETUP_LIVENESS: Duration = Duration::from_secs(1);

/// Confirms the default screens of a headless client (`SessionFrame` without a UI).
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

/// Applies one received packet 12 (`Remote_ReceiveNetPacket_12`).
///
/// A record of an invalid team index or of an empty slot is dropped with a warning,
/// exactly as the receiver of the oracle does; a repeated copy of a record that is
/// already known simply replaces it.
fn accept_supply(
    kinds: &[TeamKind; PLAYER_TEAM_COUNT],
    supplies: &mut [Option<Packet12MissionSupply>; TEAM_SLOTS],
    supply: Packet12MissionSupply,
) {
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

/// Runs the start phases of a network client and returns the supplies of every
/// playing team.
///
/// The local screens are driven through `sink` (`None` — auto-confirmed headless
/// run); the packet-12 exchange goes over the same [`HostIo`] the match uses.
///
/// # One loop for the screens and the exchange
///
/// The phase owns its loop: it polls the transport on **every** frame, so a peer's
/// packet 12 is applied while the local screens are still open, and a lost link ends
/// the phase at once. The local record goes out the moment the local screens are
/// confirmed, and the client then keeps drawing (and pumping)
/// [`crate::session::SessionFrame::mission_setup_wait_frame`] until the peers' records are in: a client
/// must never stand still on the landing screen while it waits for the other player
/// — the freeze that read as "the match hung at the landing site".
pub(crate) async fn run_mission_setup<I: HostIo>(
    game: &mut App<NetworkDispatcher>,
    io: &mut I,
    lobby: &LobbyInfo,
    config: &AppConfig,
    sink: &mut Option<NetFrame<'_>>,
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

    let kinds = team_kinds_from_nodes(lobby.player_node, &lobby.team_nodes);
    let mut supplies = lobby.mission_supplies.clone();
    // The teams whose record this client still needs. A record that the lobby already
    // collected (the peer confirmed before this client reached packet 34) is not
    // awaited twice.
    let expected: Vec<usize> = (0..PLAYER_TEAM_COUNT)
        .filter(|&team| {
            kinds[team] == TeamKind::Remote
                && supplies.get(team).is_some_and(|supply| supply.is_none())
        })
        .collect();

    let mut local_sent = false;
    let mut frames: u64 = 0;
    let mut last_stage = "";
    let mut last_liveness = Instant::now();
    let deadline = Instant::now() + MISSION_SETUP_TIMEOUT;

    loop {
        // 1. The local screens: a windowed client draws them and takes the keys, a
        //    headless one confirms the default screens in this very frame.
        if !flow.finished() {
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
        }

        // 2. `Remote_SendNetPacket_12` goes out as soon as the local screens are
        //    confirmed — before waiting for anybody, so no client can hold the
        //    exchange back.
        if flow.finished() && !local_sent {
            let local = local_supply(&flow, local_team);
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
            local_sent = true;
            last_liveness = Instant::now();
        }

        // 3. Every playing team's record is in — the world can be generated.
        let missing: Vec<usize> = expected
            .iter()
            .copied()
            .filter(|&team| supplies.get(team).is_some_and(Option::is_none))
            .collect();
        if local_sent && missing.is_empty() {
            break;
        }

        // 4. The wait is bounded and proves that the client is still drawing.
        if Instant::now() >= deadline {
            bail!(
                "mission-setup: no packet 12 from the peer teams {missing:?} in {MISSION_SETUP_TIMEOUT:?}"
            );
        }
        if local_sent {
            frames = frames.saturating_add(1);
            if last_liveness.elapsed() >= MISSION_SETUP_LIVENESS {
                tracing::info!(
                    "mission-setup: waiting for packet 12 of the peer teams {missing:?} \
                     (frames={frames})"
                );
                last_liveness = Instant::now();
            }
        }

        // 5. The transport belongs to this loop: the peer's packet 12 is applied on
        //    the frame it arrives, while the local screens are still open, and a lost
        //    link ends the phase instead of leaving both windows on the landing map.
        match io
            .next_io_event(MISSION_SETUP_POLL)
            .await
            .context("mission-setup: waiting for packet 12")?
        {
            IoEvent::Packet(Packet::Command(Command::MissionSupply(supply))) => {
                accept_supply(&kinds, &mut supplies, supply);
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

        // 6. A frame while the peers are pending: the window stays alive, the player
        //    keeps seeing the site they picked, and the phase keeps its 60 Hz budget.
        if local_sent {
            if let Some(sink) = sink.as_deref_mut() {
                if !sink.mission_setup_wait_frame(game, &flow) {
                    bail!("mission-setup: the window was closed during the start phases");
                }
            }
        }

        tokio::time::sleep(FRAME_INTERVAL).await;
    }

    for team in 0..PLAYER_TEAM_COUNT {
        // Only a remote human sends packet 12. A computer jar has no client and
        // therefore no landing records: `initialize_game_with_supplies` falls back
        // to the standard loadout at the team's default start for it.
        if kinds[team] != TeamKind::Remote {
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
    sink: &mut Option<NetFrame<'_>>,
) -> Result<GameLoopStats> {
    // The palette clock policy of a network session: the cycles are anchored to
    // the shared turn counter and then follow real frame time (`P1-4` of the
    // two-client diagnosis, `docs/qa/network-diagnosis-2026-12-09.md`). The host
    // and the guest run this one entry, so both set the same policy; a local match
    // keeps `PaletteClockPolicy::Frame`.
    game.set_palette_clock(crate::anim::PaletteClockPolicy::Turn);
    let supplies = run_mission_setup(game, io, lobby, config, sink).await?;
    game.initialize_game_with_supplies(lobby, supplies);

    // Presentation of the finished match: the lobby roster feeds the game-over
    // table (`menu_draw_game_over_screen` prints `*_team_name`), and the party's
    // Turn Time drives the HUD clock (`GameManager_SyncTurnTimer`).
    //
    // Packet 30 carries the roster at registration time, so the guest's own slot
    // is still empty there (its 35/36 reach the host after the welcome). The local
    // name is known client-side, exactly like `NetworkMenuForm::from_lobby_info`
    // fills it, so the result screen shows the player names on both clients.
    let local = local_team_of(lobby, config.team_slot);
    let mut names = lobby.team_names.map(|name| name.as_str().into_owned());

    if names[usize::from(local.0)].is_empty() {
        // The Multiplayer Setup Menu name of packets 35/36 (F-a), not the launch
        // configuration: the lobby is where the player entered it.
        names[usize::from(local.0)] = options
            .player_name
            .clone()
            .unwrap_or_else(|| config.player_name.clone());
    }
    game.set_match_team_names(names);
    // The human turn clock is **the party Turn Time**: `ini_timer` of the lobby
    // block (`Turn Time` of the `Options` screen / the host's packet 30/37), never
    // a compiled-in default. A match without a party block has no human clock at
    // all (`0` — no limit), so the port does not silently fall back to 180 s.
    let party_timer = lobby.settings.as_ref().map(|settings| settings.ini_timer);
    let turn_timer = party_timer.unwrap_or(0);
    if party_timer.is_none() {
        tracing::warn!(
            "network turn timer: the lobby has no party settings block; human turn limit is off"
        );
    }
    tracing::info!("network turn timer: {turn_timer} s (party settings[\"timer\"])");
    game.set_network_turn_timer(turn_timer);

    let stats = game.run_game_loop(io, options, sink).await?;

    // `MAX_NET_PROFILE=1`: the final per-frame profile of the session (the
    // periodic lines are written every 300 frames by the play loop).
    if crate::net::perf::enabled() {
        tracing::info!("{}", crate::net::perf::summary());
    }

    // A match that ended by its victory condition leaves the round's last barrier
    // packets in the transport queue: every client stops the loop at the same barrier,
    // but ENet only flushes while somebody pumps it. Without this drain the client that
    // stopped first never delivers its `45`, the peer sits at the barrier until its host
    // timeout (90 s) and the match reads as "won, then hung".
    if stats.game_over {
        drain_transport(io).await;
    }

    // The match is over (`check_end_game_conditions`): the result of the round that
    // closed it is in the state. Store it as the same `ResultRecord` a local match
    // builds, so `Screen::GameOver` paints both through the one result path.
    let local = game.universe.dispatcher().local_team();
    let status = game.state_ref().evaluate_status();
    let turn = game.state_ref().turn_counter();
    game.set_match_result(crate::winloss::session_result(
        local,
        status,
        result_team_names(game),
        turn,
    ));

    log_match_result(game);
    if let Some(frame_sink) = sink.as_deref_mut() {
        if !frame_sink.session_over(game) {
            tracing::info!("match over: the window was closed on the result screen");
        }
    }

    Ok(stats)
}

/// The team names of the result table (`*_team_name`, or the lobby player name).
///
/// A network party has the lobby `team_names` (player names); an empty slot keeps
/// the canonical `Red Team`/`Green Team` label of the same table, exactly like a
/// hot-seat match.
fn result_team_names(game: &App<NetworkDispatcher>) -> [String; crate::LOCAL_TEAM_COUNT] {
    std::array::from_fn(|team| {
        let lobby = &game.match_team_names()[team];

        if lobby.is_empty() {
            crate::hotseat::team_display_name(TeamId(team as u8)).to_string()
        } else {
            lobby.clone()
        }
    })
}

/// How long the finished session keeps pumping the transport for the last barriers.
///
/// The peer needs one round trip to receive the queued `45` and close its own round;
/// the drain is bounded so a peer that is already gone does not hold the result screen.
const MATCH_END_DRAIN: Duration = Duration::from_secs(1);

/// Pumps the transport of a finished session for [`MATCH_END_DRAIN`].
///
/// The loop stops pumping the moment it sees the end condition, so this is the only
/// chance for the queued barrier packets to reach the peers (ENet flushes during the
/// service loop). Events that arrive here belong to the finished match and are dropped.
async fn drain_transport<I: HostIo>(io: &mut I) {
    let deadline = Instant::now() + MATCH_END_DRAIN;
    let mut events: u32 = 0;

    while Instant::now() < deadline {
        match io.next_io_event(MISSION_SETUP_POLL).await {
            Ok(IoEvent::Idle) => {}
            Ok(_) => events = events.saturating_add(1),
            Err(error) => {
                tracing::debug!("match over: the transport drain stopped: {error:#}");

                return;
            }
        }
    }

    tracing::info!("match over: transport drained ({events} events)");
}

/// Logs the finished match from the local team's point of view.
///
/// One line per client, so the two-window playtest can check that both peers agree
/// on the winner and on the places (`WinLoss_EvaluateStatus`, `winloss.cpp:53`).
fn log_match_result(game: &App<NetworkDispatcher>) {
    let state = game.state_ref();
    let status = state.evaluate_status();
    let local = game.universe.dispatcher().local_team();
    let rank = status.team_rank[usize::from(local.0)];
    let winner = (0..PLAYER_TEAM_COUNT).find(|team| status.team_rank[*team] == 1);

    tracing::info!(
        "match over: winner={} local={} rank={} turn={} teams={}",
        winner.map_or(-1, |team| team as i32),
        local.0,
        rank,
        state.turn_counter(),
        status.teams_total
    );
}
