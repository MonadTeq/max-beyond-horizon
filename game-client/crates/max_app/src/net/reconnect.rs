//! Reconnection tracking and its timeout/backoff outcomes.
//!
//! Split from `net` under HR-2.2; behaviour-neutral.

use super::*;

/// Reconnect attempt accounting — pure logic without the network.
///
/// Separates "how many and how long to try" from [`SessionHandle::start`] so that
/// the retry policy can be covered by tests with a mock connector.
#[derive(Debug, Clone)]
pub struct ReconnectTracker {
    policy: ReconnectPolicy,
    attempts: u32,
    last_error: Option<String>,
}

impl ReconnectTracker {
    /// A new tracker (before a disconnect — `attempts == 0`).
    pub fn new(policy: ReconnectPolicy) -> Self {
        Self {
            policy,
            attempts: 0,
            last_error: None,
        }
    }

    /// The policy the tracker was created with.
    pub fn policy(&self) -> ReconnectPolicy {
        self.policy
    }

    /// How many attempts have already been made.
    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    /// How many attempts are left.
    pub fn remaining(&self) -> u32 {
        self.policy.attempts.saturating_sub(self.attempts)
    }

    /// Text of the last error (for the final report).
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// Starts a round after [`SessionEvent::Disconnected`].
    ///
    /// Resets the previous round's counter and the last error.
    pub fn note_disconnect(&mut self) {
        self.attempts = 0;
        self.last_error = None;
    }

    /// Number of the next attempt or `None` when the attempts are exhausted/disabled.
    pub fn next_attempt(&mut self) -> Option<u32> {
        if self.attempts >= self.policy.attempts {
            return None;
        }
        self.attempts = self.attempts.saturating_add(1);
        Some(self.attempts)
    }

    /// Records the failure reason of the current attempt.
    pub fn record_failure(&mut self, error: impl std::fmt::Display) {
        self.last_error = Some(error.to_string());
    }
}

/// Outcome of a reconnect attempt.
pub enum ReconnectOutcome<T> {
    /// The transport was restored (a new session in `value`).
    Restored {
        /// A new ENet session (for the tracker — `()`).
        value: T,
        /// Number of the successful attempt.
        attempts: u32,
    },
    /// All attempts failed; `attempts` — how many were made.
    Exhausted {
        /// Number of attempts made.
        attempts: u32,
    },
    /// `ReconnectPolicy::attempts == 0`.
    Disabled,
}

/// Performs reconnect attempts through an arbitrary `connect`.
///
/// The function knows nothing about the network: tests pass a mock connector, production
/// code — [`SessionHandle::start`]. Each attempt is bounded by
/// [`ReconnectPolicy::timeout`], between failures — [`ReconnectPolicy::backoff`].
pub(crate) async fn reconnect_with<T, F, Fut>(
    tracker: &mut ReconnectTracker,
    mut connect: F,
) -> ReconnectOutcome<T>
where
    F: FnMut(u32) -> Fut,
    Fut: std::future::Future<Output = Result<T, SessionError>>,
{
    let policy = tracker.policy();

    if policy.attempts == 0 {
        tracing::warn!("reconnect: автоматическое переподключение выключено (0 попыток)");
        return ReconnectOutcome::Disabled;
    }

    loop {
        let Some(attempt) = tracker.next_attempt() else {
            let last = tracker.last_error().unwrap_or("нет данных");
            tracing::error!(
                "reconnect: попытки исчерпаны ({}/{}), последняя ошибка: {last}",
                tracker.attempts(),
                policy.attempts
            );
            return ReconnectOutcome::Exhausted {
                attempts: tracker.attempts(),
            };
        };

        tracing::warn!(
            "reconnect: retrying — попытка {attempt}/{} (таймаут {:?})",
            policy.attempts,
            policy.timeout
        );

        let attempt_timeout = policy.timeout.max(Duration::from_millis(1));
        match tokio::time::timeout(attempt_timeout, connect(attempt)).await {
            Ok(Ok(value)) => {
                tracing::info!(
                    "reconnect: ENet+TP00 восстановлены (попытка {attempt}/{})",
                    policy.attempts
                );
                return ReconnectOutcome::Restored {
                    value,
                    attempts: attempt,
                };
            }
            Ok(Err(error)) => {
                tracker.record_failure(&error);
                tracing::warn!(
                    "reconnect: попытка {attempt}/{} не удалась: {error}",
                    policy.attempts
                );
            }
            Err(_) => {
                tracker.record_failure(format!("таймаут {:?}", policy.timeout));
                tracing::warn!(
                    "reconnect: попытка {attempt}/{} — таймаут {:?}",
                    policy.attempts,
                    policy.timeout
                );
            }
        }

        if tracker.remaining() > 0 && !policy.backoff.is_zero() {
            tracing::debug!(
                "reconnect: пауза {:?} перед следующей попыткой",
                policy.backoff
            );
            tokio::time::sleep(policy.backoff).await;
        }
    }
}

/// Reconnects an existing session: ENet connect + `TP 00` again.
///
/// On success it replaces `handle` with a new session. The game state is not reset;
/// [`pump_events`] after returning publishes resume-54 and continues the barriers
/// (`docs/protocol.md` §9).
pub(crate) async fn reconnect_session(
    handle: &mut SessionHandle,
    config: &SessionConfig,
    policy: ReconnectPolicy,
) -> ReconnectOutcome<()> {
    let mut tracker = ReconnectTracker::new(policy);
    tracker.note_disconnect();

    let outcome = reconnect_with(&mut tracker, |_attempt| {
        let config = config.clone();
        async move { SessionHandle::start(config).await }
    })
    .await;

    match outcome {
        ReconnectOutcome::Restored { value, attempts } => {
            *handle = value;
            ReconnectOutcome::Restored {
                value: (),
                attempts,
            }
        }
        ReconnectOutcome::Exhausted { attempts } => ReconnectOutcome::Exhausted { attempts },
        ReconnectOutcome::Disabled => ReconnectOutcome::Disabled,
    }
}
