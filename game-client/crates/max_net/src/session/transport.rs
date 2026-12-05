//! The session transport: connect, TP 00 handshake, event loop and packet sends.
//!
//! Split from `session` under HR-2.2; behaviour-neutral.

use super::*;

/// A connected + handshaken session (not yet running).
#[derive(Debug)]
pub struct Session {
    config: SessionConfig,
    host: Host,
    peer: Peer,
    local_handshake: Handshake,
    barrier: BarrierTracker,
}

impl Session {
    /// Connects to the headless server and performs the TP 00 exchange.
    pub async fn connect(config: SessionConfig) -> Result<Self, SessionError> {
        enet::initialize()?;
        let ip = resolve_ipv4(&config.host, config.port).await?;
        let address = enet::address(ip, config.port)?;
        let mut host = Host::client(CHANNEL_COUNT)?;
        let mut peer = host.connect(address, CHANNEL_COUNT)?;
        host.flush();

        // 1. Wait for the ENet connect event.
        let deadline = Instant::now() + config.connect_timeout;
        let mut connected = false;
        while !connected {
            while let Some(event) = host.service(0)? {
                match event.kind {
                    EventKind::Connect => {
                        if let Some(connected_peer) = event.peer {
                            peer = connected_peer;
                        }
                        connected = true;
                    }
                    EventKind::Disconnect => {
                        return Err(SessionError::Disconnected { stage: "connect" })
                    }
                    EventKind::Receive | EventKind::None => {}
                }
            }
            if !connected {
                if Instant::now() >= deadline {
                    return Err(SessionError::Timeout {
                        stage: "connect",
                        timeout: config.connect_timeout,
                    });
                }
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        }

        // 2. Send TP 00 and wait for the peer's copy (or TP 03).
        let local_handshake =
            Handshake::new(config.game_version, config.ticket.clone(), config.data_hash);
        let hello = local_handshake.encode()?;
        host.send(peer, CHANNEL_TP, &hello)?;
        host.flush();

        let deadline = Instant::now() + config.handshake_timeout;
        loop {
            while let Some(event) = host.service(0)? {
                match event.kind {
                    EventKind::Disconnect => {
                        host.disconnect_now(peer, 0);
                        return Err(SessionError::Disconnected { stage: "handshake" });
                    }
                    EventKind::Receive if event.channel == CHANNEL_TP => {
                        let Some(payload) = event.payload.as_deref() else {
                            continue;
                        };
                        match TransportPacket::decode(payload) {
                            Ok(TransportPacket::Hello(remote)) => {
                                if let Err(reason) = local_handshake.validate_peer(&remote) {
                                    let reject = Reject::new(&local_handshake, reason);
                                    if let Ok(bytes) = reject.encode() {
                                        let _ = host.send(peer, CHANNEL_TP, &bytes);
                                        host.flush();
                                    }
                                    host.disconnect_later(peer, 0);
                                    return Err(SessionError::Handshake(
                                        HandshakeError::Rejected {
                                            reason,
                                            reason_text: reason.text().to_string(),
                                        },
                                    ));
                                }
                                return Ok(Self {
                                    barrier: BarrierTracker::new(BarrierTiming {
                                        repeat: config.barrier_repeat,
                                        timeout: config.barrier_timeout,
                                    }),
                                    config,
                                    host,
                                    peer,
                                    local_handshake,
                                });
                            }
                            Ok(TransportPacket::Reject(reject)) => {
                                host.disconnect_now(peer, 0);
                                return Err(SessionError::Handshake(HandshakeError::Rejected {
                                    reason: reject.reason,
                                    reason_text: reject.reason_text,
                                }));
                            }
                            Err(error) => {
                                return Err(SessionError::Handshake(error));
                            }
                        }
                    }
                    // APPL packets before verification are dropped
                    // (`docs/protocol.md` §7).
                    EventKind::Receive | EventKind::Connect | EventKind::None => {}
                }
            }

            if Instant::now() >= deadline {
                host.disconnect_now(peer, 0);
                return Err(SessionError::Timeout {
                    stage: "handshake",
                    timeout: config.handshake_timeout,
                });
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    }

    /// Session configuration.
    pub const fn config(&self) -> &SessionConfig {
        &self.config
    }

    /// The local TP 00 copy sent to the server.
    pub const fn local_handshake(&self) -> &Handshake {
        &self.local_handshake
    }

    /// Starts the session on the current tokio runtime.
    pub fn start(self) -> SessionHandle {
        let (command_tx, command_rx) = mpsc::channel(64);
        let (event_tx, event_rx) = mpsc::channel(256);
        let task = tokio::spawn(self.run(command_rx, event_tx));
        SessionHandle {
            commands: command_tx,
            events: event_rx,
            task,
        }
    }

    async fn run(
        mut self,
        mut commands: mpsc::Receiver<SessionCommand>,
        events: mpsc::Sender<SessionEvent>,
    ) {
        if events.send(SessionEvent::HandshakeOk).await.is_err() {
            return;
        }

        let tick = self.config.service_tick.max(Duration::from_millis(1));
        // ENet must be serviced even while the application keeps sending.
        //
        // A `sleep(tick)` future created inside the `select!` restarts its
        // deadline on every iteration: during a barrier the game loop queues an
        // 01 frame barrier (and repeats every 3 s) far more often than `tick`,
        // so the command arm always won, the socket was never polled and the
        // relayed 00/52/45 packets sat unread in the ENet queue forever — the
        // barrier reported "no peers" after 30 s even though the server had
        // already forwarded every report. [`tokio::time::Interval`] keeps an
        // absolute deadline and `biased` lets a due tick win over an
        // always-ready command channel.
        let mut service = tokio::time::interval(tick);
        service.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        loop {
            tokio::select! {
                biased;
                _ = service.tick() => {
                    match self.pump(&events).await {
                        Ok(true) => {}
                        Ok(false) => break,
                        Err(error) => {
                            let _ = events.send(SessionEvent::Error(error)).await;
                            break;
                        }
                    }
                    self.poll_barriers(&events).await;
                }
                command = commands.recv() => {
                    match command {
                        Some(SessionCommand::Send(packet)) => {
                            if let Err(error) = self.send_packet(&packet) {
                                let _ = events.send(SessionEvent::Error(error)).await;
                            }
                        }
                        Some(SessionCommand::SendUntracked(packet)) => {
                            if let Err(error) = self.send_raw(&packet) {
                                let _ = events.send(SessionEvent::Error(error)).await;
                            }
                        }
                        Some(SessionCommand::SendFrame(frame)) => {
                            if let Err(error) = self.send_frame_bytes(&frame) {
                                let _ = events.send(SessionEvent::Error(error)).await;
                            }
                        }
                        Some(SessionCommand::ClearBarriers) => self.barrier.clear(),
                        Some(SessionCommand::Disconnect) | None => {
                            self.host.disconnect_later(self.peer, 0);
                            self.host.flush();
                            break;
                        }
                    }
                }
            }
        }

        let _ = events.send(SessionEvent::Disconnected).await;
    }

    /// Drains ENet events; returns `Ok(false)` when the peer disconnected.
    async fn pump(&mut self, events: &mpsc::Sender<SessionEvent>) -> Result<bool, SessionError> {
        loop {
            let Some(event) = self.host.service(0)? else {
                return Ok(true);
            };
            match event.kind {
                EventKind::Disconnect => {
                    let _ = events.send(SessionEvent::Disconnected).await;
                    return Ok(false);
                }
                EventKind::Connect => {}
                EventKind::Receive => {
                    let Some(payload) = event.payload.as_deref() else {
                        continue;
                    };
                    match event.channel {
                        CHANNEL_APPL => match Packet::decode(payload) {
                            Ok(packet) => {
                                if events.send(SessionEvent::Packet(packet)).await.is_err() {
                                    return Ok(false);
                                }
                            }
                            Err(error) => {
                                // A malformed frame is a per-packet error in
                                // the C++ receiver too: report and continue.
                                if events
                                    .send(SessionEvent::Malformed { error })
                                    .await
                                    .is_err()
                                {
                                    return Ok(false);
                                }
                            }
                        },
                        CHANNEL_TP => {
                            // Late TP 03 (e.g. a ticket rejected after a
                            // reconnect attempt) is surfaced; a late TP 00 is
                            // simply ignored.
                            if let Ok(TransportPacket::Reject(reject)) =
                                TransportPacket::decode(payload)
                            {
                                let _ = events
                                    .send(SessionEvent::HandshakeRejected {
                                        reason: reject.reason,
                                        reason_text: reject.reason_text,
                                    })
                                    .await;
                                return Ok(false);
                            }
                        }
                        _ => {}
                    }
                }
                EventKind::None => {}
            }
        }
    }

    /// Sends one encoded APPL packet and tracks barrier retransmission.
    fn send_packet(&mut self, packet: &Packet) -> Result<(), SessionError> {
        self.send_raw(packet)?;
        if records_barrier(true, packet) {
            self.barrier.track(packet.clone(), Instant::now());
        }
        Ok(())
    }

    fn send_raw(&mut self, packet: &Packet) -> Result<(), SessionError> {
        let bytes = packet.encode()?;
        debug_assert!(bytes.len() <= MAX_PACKET_SIZE);
        self.host.send(self.peer, CHANNEL_APPL, &bytes)?;
        self.host.flush();
        Ok(())
    }

    /// Sends an already encoded transport frame (packets 55/56).
    fn send_frame_bytes(&mut self, frame: &[u8]) -> Result<(), SessionError> {
        debug_assert!(frame.len() <= MAX_PACKET_SIZE);
        self.host.send(self.peer, CHANNEL_APPL, frame)?;
        self.host.flush();
        Ok(())
    }

    async fn poll_barriers(&mut self, events: &mpsc::Sender<SessionEvent>) {
        for action in self.barrier.poll(Instant::now()) {
            match action {
                BarrierAction::Retransmit { packet, attempt } => {
                    if let Err(error) = self.send_raw(&packet) {
                        let _ = events.send(SessionEvent::Error(error)).await;
                        return;
                    }
                    let _ = events
                        .send(SessionEvent::BarrierDue {
                            packet: Box::new(packet),
                            attempt,
                        })
                        .await;
                }
                BarrierAction::TimedOut { packet } => {
                    let _ = events
                        .send(SessionEvent::BarrierTimeout {
                            packet: Box::new(packet),
                        })
                        .await;
                }
            }
        }
    }
}

async fn resolve_ipv4(host: &str, port: u16) -> Result<Ipv4Addr, SessionError> {
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return Ok(ip);
    }
    let iter = tokio::net::lookup_host((host, port))
        .await
        .map_err(|error| SessionError::Resolution {
            host: host.to_string(),
            port,
            reason: error.to_string(),
        })?;
    for addr in iter {
        match addr {
            SocketAddr::V4(v4) => return Ok(*v4.ip()),
            SocketAddr::V6(v6) => {
                if let Some(mapped) = v6.ip().to_ipv4_mapped() {
                    return Ok(mapped);
                }
            }
        }
    }
    Err(SessionError::Resolution {
        host: host.to_string(),
        port,
        reason: "no IPv4 address found (ENet 1.3.18 is IPv4-only)".to_string(),
    })
}
