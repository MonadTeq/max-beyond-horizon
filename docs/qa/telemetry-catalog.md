# Telemetry Catalog — metrics, spans, structured logs (A8, A9)

Author: Analyst (DeepSeek v4 Pro). Status: **all rows `planned`** — no
instrumentation beyond the Tracy zones exists yet (see §1). This document is
the only place where metric/span names are defined; test rows of
[`property-registry.md`](property-registry.md) and
[`test-catalog.md`](test-catalog.md) reference §6 and may not invent names.

## 1. Current state

- `tracing` / `tracing-subscriber` are workspace dependencies
  ([`../../game-client/Cargo.toml`](../../game-client/Cargo.toml#L41));
  `max_app`/`max_render`/`max_net` use `tracing::*` log macros.
- `max_core` has only the optional Tracy profiler zones behind the
  `profile-tracy` feature — a compile-time no-op without it
  ([`../../game-client/crates/max_core/src/tracy.rs`](../../game-client/crates/max_core/src/tracy.rs#L1));
  the zones exist at `GameState::tick`
  ([`../../game-client/crates/max_core/src/game/turn.rs`](../../game-client/crates/max_core/src/game/turn.rs#L505)),
  `process_orders`
  ([`../../game-client/crates/max_core/src/game/orders.rs`](../../game-client/crates/max_core/src/game/orders.rs#L171)),
  `GameUniverse::tick`
  ([`../../game-client/crates/max_core/src/universe/universe_lifecycle.rs`](../../game-client/crates/max_core/src/universe/universe_lifecycle.rs#L153))
  and the barrier helpers
  ([`../../game-client/crates/max_core/src/universe/universe_commands.rs`](../../game-client/crates/max_core/src/universe/universe_commands.rs#L85)).
- There are no OpenTelemetry metrics/exporter crates yet.

## 2. Non-negotiable rules (A8)

1. **Instrumentation never changes behavior.** Metrics/spans/logs must not
   change the simulation result, the CRC or the golden frames — the same
   contract the Tracy wrapper already honors
   ([`../../game-client/crates/max_core/src/tracy.rs`](../../game-client/crates/max_core/src/tracy.rs#L1),
   [`../development/profiling.md`](../development/profiling.md#L24)). Anything
   state-affecting is gated behind a feature flag like `profile-tracy`.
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
| `game_tick_duration_seconds` | histogram | `phase` (`begin`/`economy`/`orders`/`end`), `play_mode` (`turn_based`/`simultaneous_moves`), `turn_counter` | wall time of one `GameState::tick` call, measured in the facade around [`GameUniverse::tick`](../../game-client/crates/max_core/src/universe/universe_lifecycle.rs#L153); buckets: 1 ms → 1 s, ×2 steps | planned |
| `units_active` | gauge (up/down) | `team` (`red`/`green`/`blue`/`gray`/`alien`), `unit_class` (`building`/`land`/`sea`/`air`/`effect`) | set after spawn/destruction; re-derived at turn end from the unit lists | planned |
| `commands_processed_total` | counter | `command_kind` (the `Command` discriminator), `source` (`local`/`network`/`ai`), `accepted` (`true`/`false`) | incremented in the dispatcher when a command is applied/rejected | planned |
| `ai_strategy_switches_total` | counter | `team`, `from` (the `AiStrategy` discriminant), `to` | incremented when `AiPlayer::strategy` changes (setup selection and any later switch); for the driver layer — when `evaluate_strategy` returns a different `Strategy` than the current one | planned |

## 4. Spans (A8)

| Span | Parent | Attributes | Instrumentation point | Status |
|---|---|---|---|---|
| `game.tick` | — | `turn_counter`, `seq` | wraps `GameState::tick` ([`turn.rs`](../../game-client/crates/max_core/src/game/turn.rs#L505); today a `tracy_zone!`) | planned |
| `game.process_orders` | `game.tick` | `team` (when per-team), `order_count` | wraps `process_orders` ([`orders.rs`](../../game-client/crates/max_core/src/game/orders.rs#L171); today a `tracy_zone!`) | planned |
| `ai.evaluate_strategy` | driver turn | `team`, `strategy` (the result), `trigger` (`cadence`/`event`) | the strategic-layer contract [`../ai/strategic-layer-design.md`](../ai/strategic-layer-design.md#L206); call site per its §4 ([`../ai/strategic-layer-design.md`](../ai/strategic-layer-design.md#L311)) | planned |

Span naming: dot-separated, lowercase; child spans reuse the parent prefix
(`game.tick.economy` is a valid extension when the phase split lands).

## 5. Structured logs (A8)

Required fields on every log record when the telemetry layer is active:
`trace_id`, `span_id` (injected by the span context; the values come from the
tracing layer, never from the game RNG), plus the domain fields the site
already logs (`team`, `turn_counter`, packet ids).

Examples (EN, the current Russian log strings must be replaced as the sites are
touched — HR-1.1):

```text
INFO game.barrier trace_id=… span_id=… packet=00 team=red counter=1 state=waiting
WARN game.barrier trace_id=… span_id=… packet=52 team=green retransmit=2 timeout_s=30
INFO net.host_migration trace_id=… span_id=… kind=proposal epoch=3 node=4
```

Levels: `ERROR` — recoverable failures with a user-visible effect;
`WARN` — retries/timeouts/limits; `INFO` — turn/phase/barrier transitions;
`DEBUG` — per-packet detail. Determinism-relevant digests (CRC) are logged at
`INFO` with the exact hex value.

## 6. The catalog (A9)

| Metric/Span | Where instrumented | Attributes | How to verify in a test | Status |
|---|---|---|---|---|
| `game_tick_duration_seconds` | facade around `GameUniverse::tick` | `phase`, `play_mode`, `turn_counter` | a scenario test runs N ticks with the test recorder and asserts: (a) the count ≥ N, (b) every sample has `phase`/`play_mode` set, (c) the recorder reports no sample from inside `GameState` (the wall-clock rule §2.2) | planned |
| `units_active` | spawn/destroy + turn end | `team`, `unit_class` | a scenario spawns/kills known units and asserts the gauge reaches the expected value per (team, class); after destruction it returns to the baseline | planned |
| `commands_processed_total` | the dispatcher apply/reject path | `command_kind`, `source`, `accepted` | a scenario submits one accepted and one rejected `Command` per kind and asserts the counter deltas; the attribute set is bounded (no unbounded cardinality) | planned |
| `ai_strategy_switches_total` | strategy assignment (sim) / `evaluate_strategy` (driver) | `team`, `from`, `to` | the `phase5_ai_strategy.rs` scenario forces a known switch and asserts exactly one `from`/`to` transition; the driver-layer tests reuse the `ai_vs_ai.rs` harness | planned |
| `game.tick` span | `GameState::tick` | `turn_counter`, `seq` | a test opens a recorder scope, ticks once, and asserts one span with the matching `turn_counter` and `seq` | planned |
| `game.process_orders` span | `process_orders` | `team`, `order_count` | the span is a child of `game.tick` in the same trace; the test asserts the parent link and `order_count == submitted` | planned |
| `ai.evaluate_strategy` span | the driver strategic layer (contract §4 of the design doc) | `team`, `strategy`, `trigger` | the driver-layer unit test calls `evaluate_strategy` with a mocked blackboard and asserts the span attributes equal the returned `Strategy` and the trigger kind | planned |
| structured logs | every site of §5 | `trace_id`, `span_id` + domain fields | a log-capture harness (`tracing_subscriber` + a capture layer) asserts that barrier/host-migration records carry both ids and that a forced timeout emits the `WARN` with `timeout_s` | planned |

## 7. The verification pattern (test hook)

1. A **test recorder** (injection point: a no-op `Telemetry` handle owned by
   `GameUniverse`, replaced by the test with a counting recorder) collects
   metrics/spans into plain structs — no exporter, no threads, no randomness.
2. Scenario assertions live in the existing facade harness
   ([`../../game-client/crates/max_core/src/universe/scenario_tests/universe.rs`](../../game-client/crates/max_core/src/universe/scenario_tests/universe.rs#L37));
   the assertions must not read anything the recorder did not see (no hidden
   global state).
3. CI gate: `cargo nextest` runs the telemetry rows; a determinism regression
   check (the same scenario with and without the recorder must produce the same
   `state_digest`) is a mandatory companion test for every instrumented site —
   the pattern of [`../../game-client/crates/max_core/src/tracy_tests.rs`](../../game-client/crates/max_core/src/tracy_tests.rs#L11).

## 8. Open decisions (for the Architect/owner)

1. **Backend**: `tracing-opentelemetry` + an OTLP exporter vs a hand-rolled
   recorder. The first is standard; the second keeps the dependency tree small
   (a C0 concern of the AI plugin design). Decide before the first
   instrumentation lands.
2. **Metric names**: confirm the four owner-given names in §3 verbatim
   (`game_tick_duration_seconds`, `units_active`, `commands_processed_total`,
   `ai_strategy_switches_total`) — they are the OpenTelemetry convention
   (unit suffix, `_total` for counters).
3. **Where the client telemetry goes**: no exporter config exists; a headless
   run must not require a collector. Propose: telemetry off unless
   `MAXBRH_TELEMETRY=1` (mirroring `--tracy`).
4. **The `game.tick.duration` vs `phase` split**: the phase split needs the
   tick to report sub-phases; confirm the four phase names before the span
   attributes are fixed.
