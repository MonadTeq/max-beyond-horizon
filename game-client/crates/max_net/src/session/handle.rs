//! The handle of a running session: command channel, events and shutdown.
//!
//! Split from `session` under HR-2.2; behaviour-neutral.

use super::*;

/// Handle of a running session.
#[derive(Debug)]
pub struct SessionHandle {
    pub(super) commands: mpsc::Sender<SessionCommand>,
    pub(super) events: mpsc::Receiver<SessionEvent>,
    pub(super) task: JoinHandle<()>,
}

impl SessionHandle {
    /// Connects, handshakes and starts the session task.
    pub async fn start(config: SessionConfig) -> Result<Self, SessionError> {
        let session = Session::connect(config).await?;
        Ok(session.start())
    }

    /// Encodes and queues a packet. Encoding errors are returned immediately.
    pub async fn send(&self, packet: Packet) -> Result<(), SessionError> {
        packet.encode()?;
        self.commands
            .send(SessionCommand::Send(packet))
            .await
            .map_err(|_| SessionError::Closed)
    }

    /// Encodes and queues a packet **without** registering it for session
    /// retransmission.
    ///
    /// This is the retransmit path: a packet already present in the session tracker
    /// must not add another entry to it on every retransmit.
    pub async fn send_untracked(&self, packet: Packet) -> Result<(), SessionError> {
        packet.encode()?;
        self.commands
            .send(SessionCommand::SendUntracked(packet))
            .await
            .map_err(|_| SessionError::Closed)
    }

    /// Sends an already encoded **transport** frame (takeover 56/55) on
    /// channel 1.
    ///
    /// Like the host side, transport frames are outside the [`Packet`] model:
    /// packet 56 carries the takeover negotiation and is never routed through a
    /// `Dispatcher` (`PLAN-host-mode.md` §5 guardrails).
    pub async fn send_frame(&self, frame: Vec<u8>) -> Result<(), SessionError> {
        if frame.len() > MAX_PACKET_SIZE {
            return Err(SessionError::Wire(WireError::PacketTooLarge {
                size: frame.len(),
                max: MAX_PACKET_SIZE,
            }));
        }
        self.commands
            .send(SessionCommand::SendFrame(frame))
            .await
            .map_err(|_| SessionError::Closed)
    }

    /// Stops barrier retransmission (e.g. after the turn barrier was reached).
    pub async fn clear_barriers(&self) -> Result<(), SessionError> {
        self.commands
            .send(SessionCommand::ClearBarriers)
            .await
            .map_err(|_| SessionError::Closed)
    }

    /// Waits for the next event; `None` when the task ended.
    pub async fn next_event(&mut self) -> Option<SessionEvent> {
        self.events.recv().await
    }

    /// Receives with a timeout; `Ok(None)` means the task ended.
    pub async fn next_event_timeout(
        &mut self,
        timeout: Duration,
    ) -> Result<Option<SessionEvent>, SessionError> {
        match tokio::time::timeout(timeout, self.events.recv()).await {
            Ok(event) => Ok(event),
            Err(_) => Err(SessionError::Timeout {
                stage: "event",
                timeout,
            }),
        }
    }

    /// Disconnects and waits briefly for the task to finish.
    pub async fn shutdown(mut self) {
        let _ = self.commands.send(SessionCommand::Disconnect).await;
        if tokio::time::timeout(Duration::from_secs(2), &mut self.task)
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

impl Drop for SessionHandle {
    fn drop(&mut self) {
        self.task.abort();
    }
}
