//! Joining a Horizon session: retries, hash fallback and progress.
//!
//! Split from `net` under HR-2.2; behaviour-neutral.

use super::*;

/// Outcome of retrying one connection stage.
pub(crate) enum JoinRetryOutcome<T> {
    /// The connection succeeded on attempt `attempts`.
    Connected {
        /// Connector result.
        value: T,
        /// Number of the successful attempt.
        attempts: u32,
    },
    /// The attempts ran out (the errors were retryable).
    Exhausted {
        /// The last error.
        error: JoinAttemptError,
        /// How many attempts were made.
        attempts: u32,
    },
    /// An error that is pointless to retry (`TP 03` etc.).
    Rejected {
        /// Server error.
        error: JoinAttemptError,
        /// How many attempts were made.
        attempts: u32,
    },
}

/// Performs connection attempts with backoff and the total window.
///
/// The function does not know what is being connected: tests pass a mock connector,
/// production code — Horizon `JoinGame` and [`SessionHandle::start`]. Each attempt
/// is bounded by [`JoinRetryPolicy::timeout`], pauses — [`JOIN_RETRY_BACKOFF`],
/// new attempts do not start after [`JoinRetryPolicy::budget`].
pub(crate) async fn retry_join<T, F, Fut>(
    policy: JoinRetryPolicy,
    mut notify: impl FnMut(JoinProgress),
    mut connect: F,
) -> JoinRetryOutcome<T>
where
    F: FnMut(u32) -> Fut,
    Fut: std::future::Future<Output = Result<T, JoinAttemptError>>,
{
    let total = policy.total_attempts();
    let started = Instant::now();
    let mut attempts = 0u32;
    let mut last_error: Option<JoinAttemptError> = None;

    loop {
        if attempts >= total {
            break;
        }

        if attempts > 0 {
            let delay = JoinRetryPolicy::backoff_after(attempts);
            if !policy.budget.is_zero() && started.elapsed() + delay >= policy.budget {
                break;
            }
            if !delay.is_zero() {
                tracing::debug!("join: пауза {delay:?} перед попыткой {}", attempts + 1);
                tokio::time::sleep(delay).await;
            }
        }

        attempts = attempts.saturating_add(1);
        notify(JoinProgress::Attempt {
            attempt: attempts,
            total,
        });

        let attempt_timeout = policy.timeout.max(Duration::from_millis(1));
        match tokio::time::timeout(attempt_timeout, connect(attempts)).await {
            Ok(Ok(value)) => {
                return JoinRetryOutcome::Connected { value, attempts };
            }
            Ok(Err(error)) => {
                if !error.is_retryable() {
                    tracing::warn!("join: попытка {attempts}/{total} — ошибка без ретрая: {error}");
                    return JoinRetryOutcome::Rejected { error, attempts };
                }
                tracing::warn!("join: попытка {attempts}/{total} не удалась: {error}");
                last_error = Some(error);
            }
            Err(_) => {
                tracing::warn!(
                    "join: попытка {attempts}/{total} — таймаут {attempt_timeout:?} \
                     (ENet connect + TP 00)"
                );
                last_error = Some(JoinAttemptError::Timeout(attempt_timeout));
            }
        }
    }

    let error = last_error.unwrap_or(JoinAttemptError::Timeout(policy.timeout));
    JoinRetryOutcome::Exhausted {
        error,
        attempts: attempts.max(1),
    }
}

/// `data_hash` variants for the handshake — in attempt order.
///
/// Explicit `--handshake-patches` — exactly one variant (the behavior before
/// M-NET follow-ups). Without it:
///
/// 1. full hash `SHA256(MAX.RES) ‖ SHA256(PATCHES.RES)` (assets path);
/// 2. only `SHA256(MAX.RES)` — a server whose `game_data` has no
///    `PATCHES.RES` expects a 64-character `data_hash`
///    (`DataHash::from_files`: a missing file = an empty part).
///
/// The second variant is added only if a local `PATCHES.RES`
/// exists and the hashes really differ.
pub fn handshake_data_hashes(config: &AppConfig) -> Result<Vec<DataHash>> {
    let patches = config.handshake_patches_path().to_path_buf();
    let full = DataHash::from_files(&config.max_res, &patches).with_context(|| {
        format!(
            "не удалось посчитать SHA256({} + {})",
            config.max_res.display(),
            patches.display()
        )
    })?;

    let mut hashes = vec![full];
    if config.handshake_patches.is_none() && full.patches_res.is_some() {
        hashes.push(DataHash {
            max_res: full.max_res,
            patches_res: None,
        });
    }

    Ok(hashes)
}

/// Connects to the session, iterating `data_hash` variants after `TP 03`.
///
/// Logic: [`retry_join`] for each variant. A `GameData` refusal is a reason to take
/// the next variant (the ticket is the same, a repeated `JoinGame` is not needed); any
/// other refusal (`Version`, `SessionTicket`, `Unknown`) — an immediate error, as is
/// exhaustion of the retries.
pub(crate) async fn start_with_hash_fallback<T, F, Fut>(
    base_config: &SessionConfig,
    hashes: &[DataHash],
    policy: JoinRetryPolicy,
    mut notify: impl FnMut(JoinProgress),
    mut connect: F,
) -> Result<(T, DataHash, u32), JoinAttemptError>
where
    F: FnMut(SessionConfig) -> Fut,
    Fut: std::future::Future<Output = Result<T, JoinAttemptError>>,
{
    let hash_count = hashes.len().max(1);
    let mut last_reject: Option<JoinAttemptError> = None;

    for (index, hash) in hashes.iter().enumerate() {
        let mut config = base_config.clone();
        config.data_hash = *hash;

        let connect_call = |_attempt: u32| {
            let config = config.clone();
            connect(config)
        };
        let outcome = retry_join(policy, &mut notify, connect_call).await;

        match outcome {
            JoinRetryOutcome::Connected { value, attempts } => {
                return Ok((value, *hash, attempts));
            }
            JoinRetryOutcome::Rejected { error, .. } if error.is_game_data_reject() => {
                if index + 1 < hashes.len() {
                    tracing::warn!(
                        "join: сервер отверг data_hash с PATCHES.RES (GameData) — \
                         пробую вариант без PATCHES.RES"
                    );
                    notify(JoinProgress::FallbackDataHash {
                        hash: index as u32 + 2,
                        hashes: hash_count as u32,
                    });
                    last_reject = Some(error);
                    continue;
                }
                return Err(error);
            }
            JoinRetryOutcome::Rejected { error, .. } => return Err(error),
            JoinRetryOutcome::Exhausted { error, .. } => return Err(error),
        }
    }

    Err(
        last_reject.unwrap_or(JoinAttemptError::Session(SessionError::Timeout {
            stage: "join",
            timeout: policy.timeout,
        })),
    )
}

/// Retry of `Horizon JoinGame`: the server may not have registered the game yet.
///
/// Progress does not go to the window (JoinGame is gRPC, not "warming up ENet"): the line
/// `Session warming up — attempt N/M` describes `SessionHandle::start` attempts.
pub(crate) async fn join_horizon_with_retry(
    config: &AppConfig,
    options: &NetworkOptions,
) -> Result<GameJoined> {
    let game_id = options.game_id.clone();
    let password = options.password.clone();
    let connect = |_attempt: u32| {
        let config = config.clone();
        let game_id = game_id.clone();
        let password = password.clone();
        async move {
            connect_horizon(&config, &game_id, password.as_deref())
                .await
                .map_err(|error| JoinAttemptError::Horizon(format!("{error:#}")))
        }
    };

    match retry_join(options.join_retry, |_| {}, connect).await {
        JoinRetryOutcome::Connected { value, attempts } => {
            if attempts > 1 {
                tracing::info!("join: Horizon JoinGame прошёл с попытки {attempts}");
            }
            Ok(value)
        }
        JoinRetryOutcome::Exhausted { error, attempts } => Err(anyhow!(
            "не удалось войти в игру {game_id} за {attempts} попыт(ок): {error}"
        )),
        JoinRetryOutcome::Rejected { error, attempts } => Err(anyhow!(
            "Horizon JoinGame({game_id}) отклонён на попытке {attempts}: {error}"
        )),
    }
}

/// First-connection error with a hint about `--handshake-patches`.
pub(crate) fn join_failure(error: JoinAttemptError, tried_hashes: usize) -> anyhow::Error {
    if error.is_game_data_reject() && tried_hashes > 1 {
        anyhow!(
            "data_hash не принят сервером ни с PATCHES.RES, ни без него ({error}); \
             укажите --handshake-patches <PATCHES.RES, которым считает сервер>"
        )
    } else if error.is_game_data_reject() {
        anyhow!(
            "data_hash не принят сервером ({error}); сервер без PATCHES.RES ждёт хэш \
             только MAX.RES — проверьте --data-dir/--patches или укажите \
             --handshake-patches"
        )
    } else {
        anyhow!("{error}")
    }
}

/// Reports connection progress to the log and to the window (if there is a [`crate::session::SessionFrame`]).
pub(crate) fn report_join_progress(sink: &mut Option<NetFrame<'_>>, progress: JoinProgress) {
    match progress {
        JoinProgress::Attempt { attempt, total } => {
            tracing::warn!("join: сессия разогревается — попытка {attempt}/{total}");
        }
        JoinProgress::FallbackDataHash { hash, hashes } => {
            tracing::warn!(
                "join: вариантов data_hash {hashes}; пробую {hash} — только MAX.RES \
                 (PATCHES.RES-часть пуста)"
            );
        }
    }

    if let Some(sink) = sink.as_deref_mut() {
        sink.join_status(&progress.status_text());
    }
}

/// Opens the session: Horizon `JoinGame` + ENet/TP00, with retry and fallback.
pub(crate) async fn open_network_session(
    config: &AppConfig,
    options: &NetworkOptions,
    hashes: &[DataHash],
    sink: &mut Option<NetFrame<'_>>,
) -> Result<(GameJoined, SessionConfig, SessionHandle, DataHash, u32)> {
    let mut notify = |progress: JoinProgress| report_join_progress(sink, progress);

    let joined = join_horizon_with_retry(config, options).await?;
    let base_config = SessionConfig::from_joined(&joined, hashes[0]).with_player(
        &config.player_name,
        config.team_slot.min(3),
        config.clan,
    );

    let connect = |session_config: SessionConfig| async move {
        SessionHandle::start(session_config)
            .await
            .map_err(JoinAttemptError::from)
    };
    let (handle, hash, attempts) = start_with_hash_fallback(
        &base_config,
        hashes,
        options.join_retry,
        &mut notify,
        connect,
    )
    .await
    .map_err(|error| join_failure(error, hashes.len()))?;

    // Reconnect (`--reconnect-*`) must repeat the handshake with the same hash
    // the server accepted the client with.
    let mut session_config = base_config;
    session_config.data_hash = hash;

    Ok((joined, session_config, handle, hash, attempts))
}

/// Opens a direct P2P session to a host's ENet server (`--connect` without `--join`).
///
/// This is the Horizon-free variant of [`open_network_session`]: the endpoint comes
/// from the CLI, the ticket is empty (the H1 host accepts any guest), and the
/// `data_hash` fallback/retry policy is the same. The returned `SessionConfig`
/// keeps the hash the host accepted, so a reconnect repeats it.
pub(crate) async fn open_direct_session(
    config: &AppConfig,
    endpoint: &DirectEndpoint,
    options: &NetworkOptions,
    hashes: &[DataHash],
    sink: &mut Option<NetFrame<'_>>,
) -> Result<(SessionConfig, SessionHandle, DataHash, u32)> {
    let mut notify = |progress: JoinProgress| report_join_progress(sink, progress);

    let base_config = SessionConfig::new(
        endpoint.host.clone(),
        endpoint.port,
        String::new(),
        hashes[0],
    )
    .with_player(&config.player_name, config.team_slot.min(3), config.clan);

    let connect = |session_config: SessionConfig| async move {
        SessionHandle::start(session_config)
            .await
            .map_err(JoinAttemptError::from)
    };
    let (handle, hash, attempts) = start_with_hash_fallback(
        &base_config,
        hashes,
        options.join_retry,
        &mut notify,
        connect,
    )
    .await
    .map_err(|error| anyhow!("не удалось подключиться к хосту {endpoint}: {error}"))?;

    let mut session_config = base_config;
    session_config.data_hash = hash;

    Ok((session_config, handle, hash, attempts))
}
