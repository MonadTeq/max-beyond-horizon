//! Packet-28/29/30 lobby probe of a P2P host (`NetworkMenu::EventTextWindow`).
//!
//! The join screen cannot open the match yet when a host row is clicked: it first
//! shows the host's party (`LobbyInfo`, packet 30) and only `Ready` enters the
//! session. The oracle does the same — `EventTextWindow` sends packet 29 and waits
//! for the host's `host_node`, then `SetupScenario`/`NetSync` fill the jars
//! (`networkmenu.cpp:395-421, 909`).
//!
//! This module performs that round on a throw-away ENet session: 28 → 44 → 29 → 30,
//! maps the answer into [`LobbyInfo`] and disconnects. The full `28 → 34` lobby is
//! still [`crate::net::run_lobby`], run by `Ready`; the probe never sends packet 35,
//! so it does not occupy a jar and a later `Ready` starts from a clean roster.

use anyhow::{anyhow, Context, Result};
use max_net::{
    LobbyPacket, Packet, SessionConfig, SessionError, SessionEvent, SessionHandle, WireName,
};

use super::lobby::choose_team_slot;
use super::{handshake_data_hashes, LobbyInfo};
use crate::net::DirectEndpoint;
use crate::AppConfig;
use max_core::enums::TeamClan;

/// Probes the host at `endpoint` and returns the packet-30 lobby snapshot.
///
/// The `data_hash` variants are tried in the same order as the full join, so a
/// host without `PATCHES.RES` answers on the second variant.
pub fn probe_p2p_host(
    config: &AppConfig,
    endpoint: &DirectEndpoint,
    player_name: &str,
    team_slot: u8,
    clan: TeamClan,
    timeout: std::time::Duration,
) -> Result<LobbyInfo, String> {
    let hashes = handshake_data_hashes(config).map_err(|error| format!("data_hash: {error:#}"))?;
    let timeout = timeout.max(std::time::Duration::from_millis(100));
    let player = player_name.to_string();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("probe runtime: {error}"))?;

    runtime.block_on(async move {
        let mut last_error: Option<String> = None;

        for hash in &hashes {
            let session_config =
                SessionConfig::new(endpoint.host.clone(), endpoint.port, String::new(), *hash)
                    .with_player(player.as_str(), team_slot.min(3), clan);
            let handle = tokio::time::timeout(timeout, SessionHandle::start(session_config))
                .await
                .map_err(|_| format!("probe: connect {endpoint} timed out"))?
                .map_err(|error| error.to_string())?;

            match probe_once(handle, &player, team_slot, timeout).await {
                Ok(info) => return Ok(info),
                Err(error) => last_error = Some(error.to_string()),
            }
        }

        Err(last_error.unwrap_or_else(|| "probe: no data_hash variant worked".to_string()))
    })
}

/// One connected session: sends 28, registers with 29 and waits for 30.
async fn probe_once(
    mut handle: SessionHandle,
    player_name: &str,
    team_slot: u8,
    timeout: std::time::Duration,
) -> Result<LobbyInfo> {
    let deadline = tokio::time::Instant::now() + timeout;

    handle
        .send(Packet::Lobby(LobbyPacket::EnterLobby { node: 0 }))
        .await
        .context("probe: отправка пакета 28")?;

    let mut info = LobbyInfo::default();

    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return Err(anyhow!("probe: хост не ответил пакетом 30 за {timeout:?}"));
        }

        let event = match handle
            .next_event_timeout(remaining.min(std::time::Duration::from_millis(100)))
            .await
        {
            Ok(Some(event)) => event,
            Ok(None) => return Err(anyhow!("probe: сессия закрылась до пакета 30")),
            Err(SessionError::Timeout { .. }) => continue,
            Err(error) => Err(error).context("probe: ожидание пакета")?,
        };

        match event {
            SessionEvent::HandshakeOk => info.handshake = true,
            SessionEvent::Packet(Packet::Lobby(LobbyPacket::HostAnnounce {
                player_node, ..
            })) => {
                info.host_node = player_node;
                handle
                    .send(Packet::Lobby(LobbyPacket::Register {
                        host_node: player_node,
                    }))
                    .await
                    .context("probe: отправка пакета 29")?;
            }
            SessionEvent::Packet(Packet::Lobby(LobbyPacket::Welcome(welcome))) => {
                info.player_node = welcome.player_node;
                info.host_node = welcome.host_node;
                info.team_nodes = welcome.team_nodes;
                info.team_names = welcome.team_names;
                info.settings = Some(welcome.settings.clone());
                patch_own_slot(&mut info, player_name, team_slot);
                handle.shutdown().await;

                return Ok(info);
            }
            SessionEvent::Disconnected => {
                return Err(anyhow!("probe: хост разорвал сессию до пакета 30"))
            }
            SessionEvent::HandshakeRejected {
                reason,
                reason_text,
            } => {
                return Err(anyhow!(
                    "probe: handshake rejected: {reason:?} ({reason_text})"
                ))
            }
            SessionEvent::Error(error) => return Err(anyhow!("probe: {error}")),
            other => tracing::debug!("probe: event {other:?}"),
        }
    }
}

/// Places the local node into the free jar the full join would take
/// (`run_lobby`: `choose_team_slot` + `NetworkMenu::NetSync`).
fn patch_own_slot(info: &mut LobbyInfo, player_name: &str, team_slot: u8) {
    if info.player_node <= 4 {
        return;
    }
    let slot = usize::from(choose_team_slot(
        team_slot.min(3),
        info.player_node,
        &info.team_nodes,
    ));

    info.team_nodes[slot] = info.player_node;
    if info.team_names[slot].as_str().trim().is_empty() {
        info.team_names[slot] = WireName::from(player_name);
    }
}
