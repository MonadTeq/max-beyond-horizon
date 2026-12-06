# Telemetry Catalog — metrics, spans, structured logs (A8, A9)

Author: Analyst (DeepSeek v4 Pro). Status: **implemented** — the wave 2a
OpenTelemetry stack is in the workspace and the catalog rows below are the
shipped names and attributes (2026-12-06). This document is the only place
where metric/span names are defined; test rows of
[`property-registry.md`](property-registry.md) and
[`test-catalog.md`](test-catalog.md) reference §6 and may not invent names.

The instrumentation contract is
[`test-infrastructure-design.md` §11](test-infrastructure-design.md#L518)
(Ar9/D13): observation only, public facade methods only, and the exporter
compiled behind the `telemetry` feature (default OFF).

## 1. Current state

- The OpenTelemetry stack is in the workspace dependency table:
  `tracing-opentelemetry` 0.30, `opentelemetry` / `opentelemetry_sdk` /
  `opentelemetry-otlp` / `opentelemetry-stdout` 0.29
  ([`../../game-client/Cargo.toml`](../../game-client/Cargo.toml)).
  `max_app` exposes it behind the `telemetry` feature (default OFF); `max_core`
  links only the `opentelemetry` meter API under its own `telemetry` feature,
  and `tracing` unconditionally.
- `max_app::telemetry::init` installs the OTLP/HTTP span and metric exporters
  (`reqwest-blocking-client`, HTTP/protobuf, no tonic) only when
  `--debug-trace` / `MAXBRH_DEBUG_TRACE=1` requests them
  ([`../../game-client/crates/max_app/src/telemetry.rs`](../../game-client/crates/max_app/src/telemetry.rs)).
  The exporters receive the complete per-signal URLs
  `<base>/v1/traces` and `<base>/v1/metrics` (§4.1).
- The four metrics are recorded through the process-global meter that `init`
  installs ([`../../game-client/crates/max_core/src/telemetry.rs`](../../game-client/crates/max_core/src/telemetry.rs));
  without the feature or without a meter provider every `record_*` call is a
  compile-time or run-time no-op.
- The spans are on the **public facade** methods `GameUniverse::tick` and
  `GameUniverse::process_orders`
  ([`universe_lifecycle.rs`](../../game-client/crates/max_core/src/universe/universe_lifecycle.rs#L158),
  [`universe_turn.rs`](../../game-client/crates/max_core/src/universe/universe_turn.rs#L134)),
  not on the private `GameState` methods.
- The verification tests live in
  [`../../game-client/crates/max_app/tests/telemetry.rs`](../../game-client/crates/max_app/tests/telemetry.rs)
  and its `support/` modules (category `telemetry`, `PR-T-001`–`PR-T-011`); the
  `tests/telemetry` category is their navigational pointer.

## 2. Non-negotiable rules (A8)

1. **Instrumentation never changes behavior.** Metrics/spans/logs must not
   change the simulation result, the CRC or the golden frames — the same
   contract the Tracy wrapper honors
   ([`../../game-client/crates/max_core/src/tracy.rs`](../../game-client/crates/max_core/src/tracy.rs#L1),
   [`../development/profiling.md`](../development/profiling.md#L24)). The
   neutrality test is `PR-T-003`
   (`tracing_is_neutral_to_the_crc`).
2. **No wall-clock in the simulation** (HR-3.4,
   [`../development/hard-requirements.md`](../development/hard-requirements.md#L85)):
   duration measurements (`Instant`) live **outside** the deterministic core —
   in the facade (`GameUniverse`) and the app loop, never in `GameState`.
3. **Logs are EN, structured, UTF-8** (HR-1.1,
   [`../development/hard-requirements.md`](../development/hard-requirements.md#L19));
   log messages and field names are snake_case, values carry units in the field
   name (`_seconds`, `_total`).
4. **One name, one meaning.** A name added to §6 is canonical; a second
   implementation must reuse it, not fork it.

## 3. Metrics (A8)

Cardinality note: every metric carries a bounded attribute set (no unit ids,
no team names as values — enum discriminants only), so the exporter cost stays
flat during a match.

| Metric | Type | Attributes | Semantics / update point | Status |
|---|---|---|---|---|
| `game_tick_duration_seconds` | histogram (`f64`, seconds) | `phase` (`begin`/`orders`) | wall time around the public facade: `begin` is the whole `GameUniverse::tick` call and `orders` is the `GameUniverse::process_orders` call ([`universe_lifecycle.rs`](../../game-client/crates/max_core/src/universe/universe_lifecycle.rs#L222), [`universe_turn.rs`](../../game-client/crates/max_core/src/universe/universe_turn.rs#L144)); explicit sub-second buckets (§3.1); the `economy`/`end` sub-phases remain planned | implemented |
| `units_active` | gauge (`u64`) | `team` (`red`/`green`/`blue`/`gray`/`alien`) | re-derived from the unit lists at the end of every facade `tick` and recorded once per team slot ([`universe_lifecycle.rs`](../../game-client/crates/max_core/src/universe/universe_lifecycle.rs#L228)); no `unit_class` attribute in the shipped version | implemented |
| `commands_processed_total` | counter (`u64`) | `type` (the `Command`/`PacketKind` discriminator, snake_case; `state_sync` for packet 54), `accepted` (`true`/`false`) | incremented once per command on both command channels: the dispatcher apply/reject path ([`max_core/src/telemetry.rs`](../../game-client/crates/max_core/src/telemetry.rs#L152)) and the immediate entry `GameUniverse::apply_now`/`apply_barrier`/`apply_state_sync` ([`universe_commands.rs`](../../game-client/crates/max_core/src/universe/universe_commands.rs#L17)); no `source` attribute in the shipped version | implemented |
| `ai_strategy_switches_total` | counter (`u64`) | `team`, `from` (the `AiStrategy` discriminant), `to` | incremented when `AiPlayer::select_strategy` changes the strategy ([`strategy_choice.rs`](../../game-client/crates/max_core/src/ai/strategy/strategy_choice.rs#L374)); the driver-layer `evaluate_strategy` counterpart is not implemented yet | implemented (in-sim selection) |

### 3.1 Tick histogram buckets

`game_tick_duration_seconds` sets the explicit bucket boundaries from
`max_core::telemetry::TICK_DURATION_BUCKETS_SECONDS` (seconds):

```text
0.0001, 0.0005, 0.001, 0.002, 0.005, 0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1
```

The SDK default buckets started at 0 s with a wide step, so a sub-second tick
collapsed into one bucket and `histogram_quantile` could not separate cheap
ticks from expensive ones. The first explicit bucket holds samples up to
0.0001 s, the last explicit bucket up to 1 s, and the implied `+Inf` bucket
stays last. The boundaries are part of the catalog: a call site may not pass
its own (`PR-T-008` asserts the exported bounds).

## 4. Spans (A8)

| Span | Parent | Attributes | Instrumentation point | Status |
|---|---|---|---|---|
| `game.tick` | the current span (none at the app loop call site) | `tick_number`, `active_team` | `#[tracing::instrument(level = "debug", skip_all)]` on `GameUniverse::tick` ([`universe_lifecycle.rs`](../../game-client/crates/max_core/src/universe/universe_lifecycle.rs#L158)) | implemented |
| `game.process_orders` | the current span; the telemetry test calls the method outside `game.tick`, so it is not asserted to be a child | `tick_number`, `active_team`, `list_kind` (`all`) | `#[tracing::instrument(level = "debug", skip_all)]` on `GameUniverse::process_orders` ([`universe_turn.rs`](../../game-client/crates/max_core/src/universe/universe_turn.rs#L134)) | implemented |
| `ai.evaluate_strategy` | driver turn | `team`, `strategy`, `trigger` | the strategic-layer contract [`../ai/strategic-layer-design.md`](../ai/strategic-layer-design.md#L206); the driver layer has not landed | planned |

Span naming: dot-separated, lowercase; child spans reuse the parent prefix
(`game.tick.economy` is a valid extension when the phase split lands).

### 4.1 Export paths

The OTLP/HTTP exporter takes a complete URL, so `max_app::telemetry` appends
the signal path to the configured base:

| Signal | URL | Receiver |
|---|---|---|
| traces | `<base>/v1/traces` | any OTLP/HTTP trace receiver |
| metrics | `<base>/v1/metrics` | the Prometheus OTLP receiver (`--web.enable-otlp-receiver`) |

`--metrics-endpoint <port>` (or `MAXBRH_OTLP_ENDPOINT=<base>`) sets the base;
`TelemetryConfig::traces_endpoint` / `metrics_endpoint` build the two URLs and
a trailing slash on the base is accepted. `PR-T-004`
(`otlp_export_reaches_a_local_receiver`) asserts that a local receiver sees
`/v1/metrics` and `/v1/traces` and never the bare `/`.

## 5. Structured logs (A8)

Required fields on every log record when the telemetry layer is active:
`trace_id`, `span_id` (injected by the span context; the values come from the
tracing layer, never from the game RNG), plus the domain fields the site
already logs (`team`, `tick_number`, packet ids).

The `fmt` layer of a telemetry run uses `TelemetryFormat`
([`../../game-client/crates/max_app/src/telemetry.rs`](../../game-client/crates/max_app/src/telemetry.rs)),
which prefixes `trace_id=… span_id=…` when a valid OpenTelemetry context is
present; records outside any span keep the plain layout.

Examples (EN):

```text
INFO game.barrier trace_id=… span_id=… packet=00 team=red counter=1 state=waiting
WARN game.barrier trace_id=… span_id=… packet=52 team=green retransmit=2 timeout_s=30
INFO net.host_migration trace_id=… span_id=… kind=proposal epoch=3 node=4
```

Levels: `ERROR` — recoverable failures with a user-visible effect;
`WARN` — retries/timeouts/limits; `INFO` — turn/phase/barrier transitions;
`DEBUG` — per-packet detail. Determinism-relevant digests (CRC) are logged at
`INFO` with the exact hex value. The log fields are implemented but have no
dedicated capture test yet.

## 6. The catalog (A9)

| Metric/Span | Where instrumented | Attributes | How to verify in a test | Status |
|---|---|---|---|---|
| `game_tick_duration_seconds` | facade around `GameUniverse::tick` (`begin`) and `GameUniverse::process_orders` (`orders`) | `phase` | `PR-T-008` `tick_duration_histogram_records_the_begin_and_orders_phases`: the `ManualReader` snapshot has one positive `begin` sample and one positive `orders` sample, each with `phase` as the only attribute and the catalog's explicit bucket bounds (§3.1) | implemented, tested |
| `units_active` | end of every facade `tick`, re-derived from the unit lists | `team` | `PR-T-007` `units_active_gauge_tracks_spawn_and_destruction`: spawn an extra red tank → `red=2`, destroy it → `red=1`, green stays `1` | implemented, tested |
| `commands_processed_total` | the dispatcher apply/reject path and the immediate channel (`apply_now`/`apply_barrier`/`apply_state_sync`) | `type`, `accepted` | `PR-T-006` `commands_counter_grows_by_n`: 7 submitted seeds → `+7`; the `type`/`accepted` attributes are present. `PR-T-011` `immediate_channel_commands_are_counted`: 3 `apply_now` seeds → `type=seed, accepted=true` `+3`; a rejected `apply_state_sync` → `type=state_sync, accepted=false` `+1` | implemented, tested |
| `ai_strategy_switches_total` | `AiPlayer::select_strategy` | `team`, `from`, `to` | `PR-T-009` `strategy_switch_counter_records_the_transition`: a forced `Missiles` selection records one `random → missiles` transition for `red` | implemented, tested |
| `game.tick` span | `GameUniverse::tick` (public facade) | `tick_number`, `active_team` | `PR-T-002` `debug_run_emits_exactly_the_cataloged_spans`: the DEBUG span-name set is exactly `game.tick` + `game.process_orders`, and the tick span has a positive duration | implemented, tested |
| `game.process_orders` span | `GameUniverse::process_orders` (public facade) | `tick_number`, `active_team`, `list_kind` | the same `PR-T-002` span-set gate; no private-method span may appear | implemented, tested |
| `ai.evaluate_strategy` span | the driver strategic layer (contract §4 of the design doc) | `team`, `strategy`, `trigger` | the driver-layer unit test calls `evaluate_strategy` with a mocked blackboard and asserts the span attributes equal the returned `Strategy` and the trigger kind | planned (layer not landed) |
| structured logs | every site of §5 | `trace_id`, `span_id` + domain fields | a log-capture harness (`tracing_subscriber` + a capture layer) asserts that barrier/host-migration records carry both ids and that a forced timeout emits the `WARN` with `timeout_s` | implemented (format), no dedicated test |
| OTLP export | `max_app::telemetry::init` | — | `PR-T-004` `otlp_export_reaches_a_local_receiver`: a local `TcpListener` receiver sees `/v1/metrics` and `/v1/traces`, never `/`; the metric body carries `game_tick_duration_seconds` | implemented, tested |

## 7. The verification pattern (test hook)

1. The span rows use a scoped **capture layer**
   (`tracing_subscriber::registry` + a counting `Layer`) — no exporter, no
   threads, no randomness.
2. The metric rows use the SDK's `ManualReader`: a `SharedReader` keeps a
   handle after the provider is installed, and `collect` gives the test the
   `ResourceMetrics` snapshot. This is the in-process recorder of the catalog;
   the assertions never read hidden global state.
3. The export row uses a local `TcpListener` HTTP receiver; the test parses the
   request line and body, so it asserts the exact OTLP path and metric name.
4. CI gate: `cargo nextest run --profile telemetry --features telemetry` runs
   `PR-T-001`–`PR-T-011`; the same seeded scenario with and without the DEBUG
   layers must produce identical `snapshot_bytes`/`state_digest` (`PR-T-003`).
5. The metrics are installed process-globally; the tests serialize that
   installation with a test lock, so a plain `cargo test` run is safe too.

## 8. Resolved decisions

1. **Backend** — `tracing-opentelemetry` + OTLP (D13), not a hand-rolled
   recorder; the exporter stack is confined to the `telemetry` feature
   (default OFF). Resolved in [`test-infrastructure-design.md` §11.8](test-infrastructure-design.md#L664).
2. **Metric names** — confirmed verbatim:
   `game_tick_duration_seconds`, `units_active`, `commands_processed_total`,
   `ai_strategy_switches_total` (the OpenTelemetry naming convention: unit
   suffix, `_total` counters).
3. **The client flag** — `--debug-trace` / `MAXBRH_DEBUG_TRACE=1`; a headless
   run without it never starts an exporter and needs no collector (`PR-T-005`).
4. **The tick phase split** — `begin` and `orders` are implemented; `economy`
   and `end` stay planned until the tick reports them, and the names are fixed
   here, not invented per site.
