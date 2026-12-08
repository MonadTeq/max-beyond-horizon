//! The handle of a running host: command channel, events and shutdown.
//!
//! Split from `host` under HR-2.2; behaviour-neutral.

use super::*;

/// Handle of a running [`HostSession`].
#[derive(Debug)]
pub struct HostHandle {
    pub(super) config: HostConfig,
    pub(super) commands: mpsc::Sender<HostCommand>,
    pub(super) events: mpsc::Receiver<HostEvent>,
    pub(super) task: JoinHandle<()>,
}

impl HostHandle {
    /// Binds and starts the host on the current tokio runtime.
    pub fn bind(config: HostConfig) -> Result<Self, HostError> {
        Ok(HostSession::bind(config)?.start())
    }

    /// Host configuration.
    pub const fn config(&self) -> &HostConfig {
        &self.config
    }

    /// Encodes and queues an APPL packet for one peer or for broadcast.
    ///
    /// Packets are addressed explicitly: the host's own game traffic is not
    /// relayed (`PLAN-host-mode.md` §2 — the host driver calls
    /// `send(Recipient::Broadcast, …)`). A peer that is unknown or not yet
    /// verified is skipped by the session task; encoding errors surface here.
    pub async fn send(&self, to: impl Into<Recipient>, packet: Packet) -> Result<(), HostError> {
        let frame = packet.encode()?;
        self.commands
            .send(HostCommand::Send {
                to: to.into(),
                frame,
            })
            .await
            .map_err(|_| HostError::Closed)
    }

    /// Publishes the heartbeat: broadcasts it now and repeats it on
    /// [`HostConfig::heartbeat`] until a newer heartbeat is published.
    pub async fn publish_heartbeat(&self, heartbeat: HostHeartbeat) -> Result<(), HostError> {
        self.commands
            .send(HostCommand::PublishHeartbeat(heartbeat.encode()))
            .await
            .map_err(|_| HostError::Closed)
    }

    /// Sends an already encoded **transport** frame (takeover 56, heartbeat
    /// 55, …) to one peer or to every verified peer.
    ///
    /// Unlike [`HostHandle::send`] the frame is not wrapped into a
    /// [`Packet`]: packets 55/56 are transport-only and never reach
    /// `Dispatcher::route` (`PLAN-host-mode.md` §5 guardrails).
    pub async fn send_frame(
        &self,
        to: impl Into<Recipient>,
        frame: Vec<u8>,
    ) -> Result<(), HostError> {
        if frame.len() > crate::wire::MAX_PACKET_SIZE {
            return Err(HostError::Wire(WireError::PacketTooLarge {
                size: frame.len(),
                max: crate::wire::MAX_PACKET_SIZE,
            }));
        }
        self.commands
            .send(HostCommand::Send {
                to: to.into(),
                frame,
            })
            .await
            .map_err(|_| HostError::Closed)
    }

    /// Flushes queued ENet packets (sends also flush; this is for the driver's
    /// own batching points).
    pub async fn flush(&self) -> Result<(), HostError> {
        self.commands
            .send(HostCommand::Flush)
            .await
            .map_err(|_| HostError::Closed)
    }

    /// Waits for the next host event; `None` when the task ended.
    pub async fn next_event(&mut self) -> Option<HostEvent> {
        self.events.recv().await
    }

    /// Receives with a timeout; `Ok(None)` means the task ended.
    pub async fn next_event_timeout(
        &mut self,
        timeout: Duration,
    ) -> Result<Option<HostEvent>, HostError> {
        match tokio::time::timeout(timeout, self.events.recv()).await {
            Ok(event) => Ok(event),
            Err(_) => Err(HostError::Timeout {
                stage: "event",
                timeout,
            }),
        }
    }

    /// Non-blocking drain of one event; `Ok(None)` means nothing is queued.
    ///
    /// The live host UI pumps the lobby between frames: it must not wait for a
    /// packet (the window would stall), and `next_event_timeout` with a zero
    /// duration still yields to the runtime once per call. `Err(Closed)` means
    /// the session task ended.
    pub fn try_next_event(&mut self) -> Result<Option<HostEvent>, HostError> {
        match self.events.try_recv() {
            Ok(event) => Ok(Some(event)),
            Err(tokio::sync::mpsc::error::TryRecvError::Empty) => Ok(None),
            Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => Err(HostError::Closed),
        }
    }

    /// Closes the session, disconnecting every peer.
    pub async fn shutdown(mut self) {
        let _ = self.commands.send(HostCommand::Shutdown).await;
        if tokio::time::timeout(HOST_SHUTDOWN_TIMEOUT, &mut self.task)
            .await
            .is_err()
        {
            self.task.abort();
        }
    }

    /// Aborts the task without a graceful disconnect.
    pub fn abort(self) {
        self.task.abort();
    }
}

impl Drop for HostHandle {
    fn drop(&mut self) {
        self.task.abort();
    }
}
