//! The bound ENet server: accept loop, per-peer handshake, relay and heartbeat repeat.
//!
//! Split from `host` under HR-2.2; behaviour-neutral.

use super::*;

/// One accepted peer and its transport state.
#[derive(Debug)]
struct PeerEntry {
    id: PeerId,
    peer: Peer,
    verified: bool,
}

/// Commands accepted by a running [`HostSession`].
#[derive(Debug)]
pub(crate) enum HostCommand {
    /// Send an already encoded APPL frame on channel 1.
    Send { to: Recipient, frame: Vec<u8> },
    /// Broadcast and remember a heartbeat, repeating it on the config period.
    PublishHeartbeat(Vec<u8>),
    /// Flush queued ENet packets immediately.
    Flush,
    /// Disconnect every peer and stop the task.
    Shutdown,
}

/// A bound ENet server host (not yet running).
///
/// [`HostSession::bind`] only creates and binds the socket; the accept/relay
/// loop starts with [`HostSession::start`] (or through
/// [`HostHandle::bind`]). Keeping `bind` synchronous lets callers learn about a
/// bind failure before a runtime task exists and mirrors the
/// `Session::connect`/`Session::start` split of [`crate::session`].
#[derive(Debug)]
pub struct HostSession {
    config: HostConfig,
    local_handshake: Handshake,
    /// Encoded local `TP 00`, sent to every peer on `ENET_EVENT_TYPE_CONNECT`.
    hello: Vec<u8>,
    host: Host,
    /// Accepted peers in accept order: iteration order (broadcast and relay)
    /// must be deterministic, so no hash map is used here.
    peers: Vec<PeerEntry>,
    next_peer_id: u32,
    /// Last published heartbeat frame (already encoded).
    heartbeat_frame: Option<Vec<u8>>,
}

impl HostSession {
    /// Creates the ENet server host and binds [`HostConfig::bind_ip`] /
    /// [`HostConfig::port`].
    pub fn bind(config: HostConfig) -> Result<Self, HostError> {
        config.validate()?;
        let host = Host::server(config.bind_ip, config.port, CHANNEL_COUNT)?;
        let local_handshake = Handshake::new(config.game_version, String::new(), config.data_hash);
        let hello = local_handshake.encode()?;
        Ok(Self {
            config,
            local_handshake,
            hello,
            host,
            peers: Vec::new(),
            next_peer_id: 0,
            heartbeat_frame: None,
        })
    }

    /// Host configuration.
    pub const fn config(&self) -> &HostConfig {
        &self.config
    }

    /// The local `TP 00` copy sent to every peer (empty ticket: the ticket is
    /// a lobby concern, H2).
    pub const fn local_handshake(&self) -> &Handshake {
        &self.local_handshake
    }

    /// Starts the accept/relay loop on the current tokio runtime.
    pub fn start(self) -> HostHandle {
        let config = self.config.clone();
        let (command_tx, command_rx) = mpsc::channel(HOST_COMMAND_QUEUE);
        let (event_tx, event_rx) = mpsc::channel(HOST_EVENT_QUEUE);
        let task = tokio::spawn(self.run(command_rx, event_tx));
        HostHandle {
            config,
            commands: command_tx,
            events: event_rx,
            task,
        }
    }

    async fn run(
        mut self,
        mut commands: mpsc::Receiver<HostCommand>,
        events: mpsc::Sender<HostEvent>,
    ) {
        // The service tick is absolute, not restarted per iteration: a busy
        // command channel must never starve the socket, or relayed frames sit
        // unread (the regression documented in `session.rs:518-531`).
        let mut service = tokio::time::interval(HOST_SERVICE_TICK.max(Duration::from_millis(1)));
        service.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut heartbeat_timer = (!self.config.heartbeat.is_zero()).then(|| {
            let mut timer = tokio::time::interval(self.config.heartbeat);
            timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
            timer
        });

        loop {
            tokio::select! {
                biased;
                _ = service.tick() => {
                    match self.pump(&events).await {
                        Ok(true) => {}
                        // The peer channel or the event receiver is gone; the
                        // session is over either way.
                        Ok(false) | Err(_) => break,
                    }
                }
                _ = next_heartbeat(&mut heartbeat_timer) => {
                    self.broadcast_heartbeat();
                }
                command = commands.recv() => {
                    match command {
                        Some(HostCommand::Send { to, frame }) => self.send_frame(to, &frame),
                        Some(HostCommand::PublishHeartbeat(frame)) => {
                            send_to_verified(&mut self.host, &self.peers, None, &frame);
                            self.heartbeat_frame = Some(frame);
                        }
                        Some(HostCommand::Flush) => self.host.flush(),
                        Some(HostCommand::Shutdown) | None => break,
                    }
                }
            }
        }

        self.disconnect_all();
    }

    /// Drains ENet events; `Ok(false)` means the event receiver is gone.
    async fn pump(&mut self, events: &mpsc::Sender<HostEvent>) -> Result<bool, HostError> {
        loop {
            let Some(event) = self.host.service(0)? else {
                return Ok(true);
            };
            match event.kind {
                EventKind::Connect => {
                    let Some(peer) = event.peer else {
                        continue;
                    };
                    if !self.accept(peer, events).await {
                        return Ok(false);
                    }
                }
                EventKind::Disconnect => {
                    let Some(peer) = event.peer else {
                        continue;
                    };
                    if !self.disconnect(peer, events).await {
                        return Ok(false);
                    }
                }
                EventKind::Receive => {
                    let (Some(peer), Some(payload)) = (event.peer, event.payload.as_deref()) else {
                        continue;
                    };
                    let delivered = match event.channel {
                        CHANNEL_TP => self.process_tp(peer, payload, events).await,
                        CHANNEL_APPL => self.process_appl(peer, payload, events).await,
                        _ => true,
                    };
                    if !delivered {
                        return Ok(false);
                    }
                }
                EventKind::None => {}
            }
        }
    }

    /// Registers a new ENet connection and sends the local `TP 00`.
    async fn accept(&mut self, peer: Peer, events: &mpsc::Sender<HostEvent>) -> bool {
        if self.peers.len() >= self.config.max_peers {
            // No event: the peer never entered the roster.
            self.host.disconnect_now(peer, 0);
            return true;
        }

        // The C++ server answers CONNECT with TP 00 immediately
        // (`transport_udp_default.cpp:989-992`), so the guest can validate us
        // without a round trip.
        if self.host.send(peer, CHANNEL_TP, &self.hello).is_err() {
            self.host.disconnect_now(peer, 0);
            return true;
        }
        self.host.flush();

        let id = PeerId(self.next_peer_id);
        self.next_peer_id = self.next_peer_id.wrapping_add(1);
        self.peers.push(PeerEntry {
            id,
            peer,
            verified: false,
        });

        events
            .send(HostEvent {
                peer: id,
                kind: HostEventKind::Connected,
            })
            .await
            .is_ok()
    }

    /// Removes a peer that ENet reported as disconnected.
    async fn disconnect(&mut self, peer: Peer, events: &mpsc::Sender<HostEvent>) -> bool {
        match self.index_of(peer) {
            // A peer we already dropped (rejected handshake / incoming TP 03)
            // must not produce a second `Disconnected` event.
            None => true,
            Some(index) => self.drop_peer(index, events).await,
        }
    }

    /// `TP 00`/`TP 03` of one peer (`protocol.md` §7, `session.rs:411-484`).
    async fn process_tp(
        &mut self,
        peer: Peer,
        payload: &[u8],
        events: &mpsc::Sender<HostEvent>,
    ) -> bool {
        let Some(index) = self.index_of(peer) else {
            return true;
        };
        match TransportPacket::decode(payload) {
            Ok(TransportPacket::Hello(remote)) => {
                if self.peers[index].verified {
                    // A repeated TP 00 from a verified peer is a no-op.
                    return true;
                }
                // Version/enet/protocol/data-hash checks of `protocol.md` §7.
                // H1 carries no session ticket (`HostConfig` has none): the
                // empty-ticket server accepts every guest, so ticket matching
                // is lobby policy (H2).
                if let Err(reason) = self.local_handshake.validate_peer(&remote) {
                    let reject = Reject::new(&self.local_handshake, reason);
                    if let Ok(bytes) = reject.encode() {
                        let _ = self.host.send(peer, CHANNEL_TP, &bytes);
                    }
                    // The link is dropped after the rejection is flushed.
                    self.host.flush();
                    self.host.disconnect_later(peer, 0);
                    return self.drop_peer(index, events).await;
                }

                self.peers[index].verified = true;
                let id = self.peers[index].id;

                // A late joiner learns the current epoch/turn immediately;
                // later heartbeats follow on the repeat timer.
                if let Some(frame) = self.heartbeat_frame.as_deref() {
                    let _ = self.host.send(peer, CHANNEL_APPL, frame);
                    self.host.flush();
                }

                events
                    .send(HostEvent {
                        peer: id,
                        kind: HostEventKind::Verified,
                    })
                    .await
                    .is_ok()
            }
            Ok(TransportPacket::Reject(_)) => {
                // The guest refused our TP 00 (its version/data check failed);
                // there is nothing to negotiate, so drop the link.
                self.host.disconnect_later(peer, 0);
                self.host.flush();
                self.drop_peer(index, events).await
            }
            Err(_) => {
                // A malformed channel-0 frame is a per-packet error, exactly
                // like the C++ `ProtocolErrorMessage` path: log-free ignore.
                true
            }
        }
    }

    /// APPL frame of one peer: decode, emit, copy-forward (except the source).
    async fn process_appl(
        &mut self,
        peer: Peer,
        payload: &[u8],
        events: &mpsc::Sender<HostEvent>,
    ) -> bool {
        let Some(index) = self.index_of(peer) else {
            return true;
        };
        // `protocol.md` §7: APPL frames from an unverified peer are dropped.
        if !self.peers[index].verified {
            return true;
        }
        let source = self.peers[index].id;

        // Packet 55 is host -> guest transport data; a guest must not inject
        // it and it is never relayed.
        if payload.first() == Some(&HOST_HEARTBEAT_TYPE) {
            return true;
        }

        // Invalid frames are not relayed: only well-formed APPL data is part
        // of the global order (`PLAN-host-mode.md` §2).
        let Ok(packet) = Packet::decode(payload) else {
            return true;
        };

        if events
            .send(HostEvent {
                peer: source,
                kind: HostEventKind::Packet(packet),
            })
            .await
            .is_err()
        {
            return false;
        }

        // Copy-forward the original bytes in receive order; the sender is
        // excluded (`remote.cpp:826-862`, REMOTE_MULTICAST).
        send_to_verified(&mut self.host, &self.peers, Some(source), payload);
        true
    }

    /// Sends an already encoded frame to a command destination.
    fn send_frame(&mut self, to: Recipient, frame: &[u8]) {
        match to {
            Recipient::Peer(id) => {
                if let Some(entry) = self.peers.iter().find(|entry| entry.id == id) {
                    if entry.verified {
                        let _ = self.host.send(entry.peer, CHANNEL_APPL, frame);
                        self.host.flush();
                    }
                }
            }
            Recipient::Broadcast => {
                send_to_verified(&mut self.host, &self.peers, None, frame);
            }
        }
    }

    /// Repeats the last published heartbeat to every verified peer.
    fn broadcast_heartbeat(&mut self) {
        let Some(frame) = self.heartbeat_frame.as_deref() else {
            return;
        };
        send_to_verified(&mut self.host, &self.peers, None, frame);
    }

    /// Graceful disconnect of every accepted peer (best effort).
    fn disconnect_all(&mut self) {
        for entry in &self.peers {
            self.host.disconnect_later(entry.peer, 0);
        }
        self.host.flush();
    }

    fn index_of(&self, peer: Peer) -> Option<usize> {
        let key = peer.key();
        self.peers.iter().position(|entry| entry.peer.key() == key)
    }

    /// Removes `index` and emits its single `Disconnected` event.
    async fn drop_peer(&mut self, index: usize, events: &mpsc::Sender<HostEvent>) -> bool {
        let entry = self.peers.remove(index);
        events
            .send(HostEvent {
                peer: entry.id,
                kind: HostEventKind::Disconnected,
            })
            .await
            .is_ok()
    }
}

/// Sends `frame` to every verified peer, optionally skipping `except`.
///
/// Free function taking the fields separately: it lets callers hold a borrow
/// of `heartbeat_frame`/`payload` while mutably borrowing the ENet host.
fn send_to_verified(host: &mut Host, peers: &[PeerEntry], except: Option<PeerId>, frame: &[u8]) {
    let mut sent = false;
    for entry in peers {
        if !entry.verified || Some(entry.id) == except {
            continue;
        }
        // Best effort: a failed enqueue belongs to a peer whose disconnect is
        // already queued/serviced by ENet.
        let _ = host.send(entry.peer, CHANNEL_APPL, frame);
        sent = true;
    }
    if sent {
        host.flush();
    }
}

/// Awaits the heartbeat timer, or never resolves when heartbeats are disabled.
async fn next_heartbeat(timer: &mut Option<tokio::time::Interval>) {
    match timer {
        Some(timer) => {
            timer.tick().await;
        }
        None => std::future::pending::<()>().await,
    }
}
