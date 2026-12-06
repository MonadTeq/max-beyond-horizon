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
  and its `support/` modules (category `telemetry`, `PR-T-001`–`PR-T-021`); the
  `tests/telemetry` category is their navigational pointer. The resource
  metrics of §9 are implemented and tested in the same suite.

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
| `game_tick_duration_seconds` | histogram (`f64`, seconds) | `phase` (`begin`; `orders` planned) | wall time around the public facade: `begin` is the whole `GameUniverse::tick` call ([`universe_lifecycle.rs`](../../game-client/crates/max_core/src/universe/universe_lifecycle.rs#L222)). `orders` is **planned**: the sample exists in `GameUniverse::process_orders` ([`universe_turn.rs`](../../game-client/crates/max_core/src/universe/universe_turn.rs#L144)), but `max_app` never calls that facade method — the application ticks through the internal `GameState::tick` — so no real run emits it yet. Explicit sub-second buckets (§3.1); the `economy`/`end` sub-phases remain planned too | implemented (`begin`); `orders` planned |
| `units_active` | gauge (`u64`) | `team` (`red`/`green`/`blue`/`gray`/`alien`) | re-derived from the unit lists at the end of every facade `tick` and recorded once per team slot ([`universe_lifecycle.rs`](../../game-client/crates/max_core/src/universe/universe_lifecycle.rs#L228)); no `unit_class` attribute in the shipped version | implemented |
| `commands_processed_total` | counter (`u64`) | `type` (the command discriminator, snake_case: `order_unit`/`move_with_path`/`seed`/`state_sync`/`finished_turn`/…), `accepted` (`true`/`false`) | incremented once per command on every command channel: the dispatcher apply/reject path ([`max_core/src/telemetry.rs`](../../game-client/crates/max_core/src/telemetry.rs#L152)), the immediate entry `GameUniverse::apply_now`/`apply_barrier`/`apply_state_sync` ([`universe_commands.rs`](../../game-client/crates/max_core/src/universe/universe_commands.rs#L17)), and the local turn close `GameUniverse::end_local_turn` ([`universe_turn_machine.rs`](../../game-client/crates/max_core/src/universe/universe_turn_machine.rs#L51), `type=finished_turn`). The label is the **command**, not the actor: the shipped counter has no `source` attribute, so there are no `human`/`ai` values | implemented |
| `ai_strategy_switches_total` | counter (`u64`) | `team`, `from` (the `AiStrategy` discriminant), `to` | incremented when `AiPlayer::select_strategy` changes the strategy ([`strategy_choice.rs`](../../game-client/crates/max_core/src/ai/strategy/strategy_choice.rs#L374)) **and** when the driver strategic layer switches a posture ([`max_drivers/src/strategy/rules.rs`](../../game-client/crates/max_drivers/src/strategy/rules.rs), `apply_directive`): both call the one recorder `max_core::telemetry::record_strategy_switch`, so the metric has a single implementation and a single name | implemented (in-sim selection and the driver layer) |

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

### 3.2 The `orders` phase is planned for the client

`GameUniverse::process_orders` is a public facade method with a DEBUG span and
the `orders` histogram sample, and `PR-T-008`/`PR-T-002` call it directly. No
production `max_app` path calls it: the application loop ticks through
`GameUniverse::tick`, which wraps `GameState::tick` — including its internal
`GameState::process_orders` — as one `begin` sample. Until the facade tick
reports its sub-phases, `phase="orders"` stays **PLANNED** for the client; a
direct `process_orders` call in a test is its only emitter.

## 4. Spans (A8)

| Span | Parent | Attributes | Instrumentation point | Status |
|---|---|---|---|---|
| `game.tick` | the current span (none at the app loop call site) | `tick_number`, `active_team` | `#[tracing::instrument(level = "debug", skip_all)]` on `GameUniverse::tick` ([`universe_lifecycle.rs`](../../game-client/crates/max_core/src/universe/universe_lifecycle.rs#L158)) | implemented |
| `game.process_orders` | the current span; the telemetry test calls the method outside `game.tick`, so it is not asserted to be a child | `tick_number`, `active_team`, `list_kind` (`all`) | `#[tracing::instrument(level = "debug", skip_all)]` on `GameUniverse::process_orders` ([`universe_turn.rs`](../../game-client/crates/max_core/src/universe/universe_turn.rs#L134)) | implemented; not on the `max_app` path (planned for the client, §3.2) |
| `ai.evaluate_strategy` | driver turn (the driver's tick, before the tree tick) | `team` (the catalog label, `red`/`green`/…), `chosen_strategy` (the oracle name of the returned `Strategy`, e.g. `CombinedArms`) | `#[tracing::instrument(name = "ai.evaluate_strategy", level = "debug", skip_all, fields(team, chosen_strategy))]` on `max_drivers::strategy::evaluate_strategy` ([`strategy/rules.rs`](../../game-client/crates/max_drivers/src/strategy/rules.rs)); the pure scoring + selection is the span body, so a headless run sees which posture the slot was evaluated in. The decision record (`StrategyDecision::trigger`) carries the trigger reason | implemented (`PR-T-022`) |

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
| `game_tick_duration_seconds` | facade around `GameUniverse::tick` (`begin`) and `GameUniverse::process_orders` (`orders`, called directly by the test) | `phase` | `PR-T-008` `tick_duration_histogram_records_the_begin_and_orders_phases`: the `ManualReader` snapshot has one positive `begin` sample and one positive `orders` sample, each with `phase` as the only attribute and the catalog's explicit bucket bounds (§3.1). `orders` is **planned for the client**: `max_app` ticks through `GameState::tick` and never calls the facade method (§3.2) | implemented (`begin`), `orders` planned, tested via a direct facade call |
| `units_active` | end of every facade `tick`, re-derived from the unit lists | `team` | `PR-T-007` `units_active_gauge_tracks_spawn_and_destruction`: spawn an extra red tank → `red=2`, destroy it → `red=1`, green stays `1` | implemented, tested |
| `commands_processed_total` | the dispatcher apply/reject path, the immediate channel (`apply_now`/`apply_barrier`/`apply_state_sync`) and the local turn close (`end_local_turn`) | `type`, `accepted` | `PR-T-006` `commands_counter_grows_by_n`: 7 submitted seeds → `+7`; the `type`/`accepted` attributes are present. `PR-T-011` `immediate_channel_commands_are_counted`: 3 `apply_now` seeds → `type=seed, accepted=true` `+3`; a rejected `apply_state_sync` → `type=state_sync, accepted=false` `+1`; one `end_local_turn` → `type=finished_turn, accepted=true` `+1`. `type` is the command discriminator only; no `source` attribute, so no `human`/`ai` values | implemented, tested |
| `ai_strategy_switches_total` | `AiPlayer::select_strategy` and the driver strategic layer (`apply_directive`) | `team`, `from`, `to` | `PR-T-009` `strategy_switch_counter_records_the_transition`: a forced `Missiles` selection records one `random → missiles` transition for `red`; the driver layer calls the same recorder, so a live `plugin.bt-tree` switch increments the same series | implemented, tested (in-sim); the driver path shares the recorder |
| `game.tick` span | `GameUniverse::tick` (public facade) | `tick_number`, `active_team` | `PR-T-002` `debug_run_emits_exactly_the_cataloged_spans`: the DEBUG span-name set is exactly `game.tick` + `game.process_orders`, and the tick span has a positive duration | implemented, tested |
| `game.process_orders` span | `GameUniverse::process_orders` (public facade) | `tick_number`, `active_team`, `list_kind` | the same `PR-T-002` span-set gate; no private-method span may appear. The span exists, but `max_app` never calls the facade method, so no client run emits it (§3.2) | implemented, tested via a direct facade call; planned for the client |
| `ai.evaluate_strategy` span | the driver strategic layer, `max_drivers::strategy::evaluate_strategy` | `team`, `chosen_strategy` | `PR-T-022` `the_evaluate_strategy_span_carries_the_chosen_strategy`: the scoped capture layer sees the span with `team = red` and `chosen_strategy` equal to the posture the pure function returned; the trigger reason is recorded in the blackboard's `StrategyDecision` | implemented, tested |
| structured logs | every site of §5 | `trace_id`, `span_id` + domain fields | a log-capture harness (`tracing_subscriber` + a capture layer) asserts that barrier/host-migration records carry both ids and that a forced timeout emits the `WARN` with `timeout_s` | implemented (format), no dedicated test |
| OTLP export | `max_app::telemetry::init` | — | `PR-T-004` `otlp_export_reaches_a_local_receiver`: a local `TcpListener` receiver sees `/v1/metrics` and `/v1/traces`, never `/`; the metric body carries `game_tick_duration_seconds` and, with `PR-T-017`, the resource series | implemented, tested |
| resource metrics (§9) | `max_app::resource_metrics` (sampler), `WindowPresentation` (VRAM), the `max_net` ENet choke points, the `max_render` frame hook | `mode`, `direction`, `stage`, `timing` | `PR-T-012`–`PR-T-017`, `PR-T-019`–`PR-T-021`; the rows and their assertions are in §9 | implemented and tested; `PR-T-018` (NVML) planned |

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
   `PR-T-001`–`PR-T-021`; the same seeded scenario with and without the DEBUG
   layers must produce identical `snapshot_bytes`/`state_digest` (`PR-T-003`),
   and the same scenario with the resource sampler on and off must too
   (`PR-T-015`).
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
4. **The tick phase split** — `begin` is implemented (the whole facade `tick`).
   `orders` is **planned**: the facade `GameUniverse::process_orders` records it,
   but `max_app` ticks through the internal `GameState::tick` and never calls the
   facade method (§3.2). `economy` and `end` stay planned until the tick reports
   them; the names are fixed here, not invented per site.

## 9. Resource metrics — CPU / RAM / VRAM / network (implemented)

Status: **implemented** — the owner-given resource metric set (2026-12-06),
shipped in `max_app::resource_metrics` behind the `telemetry` feature (default
OFF) and started only by `--debug-trace`. The names and attributes below are the
shipped ones: an implementation reuses them, it does not fork them (rule 4 of
§2). The design rationale and the optionality matrix are in
[`resource-metrics-design.md`](resource-metrics-design.md) (Ar10, §7 for the
sampler and §8 for the contract); the measurement lane is
`cargo nextest run --profile telemetry --features telemetry`.

The sampler (`max_app::resource_metrics::Sampler`) is application
infrastructure: one `std::thread`, interval
`RESOURCE_SAMPLE_INTERVAL_MS = 1000`, started from `max_app::telemetry::init`
only after the OTLP pipeline is installed. It reads OS counters and the
`max_net` atomics, records through the same process-global meter and export path
as §3 (§4.1), and never touches `max_core` or simulation state. The VRAM and GPU
frame values are recorded by the render/window path, not by the sampler thread.

| Metric | Type | Attributes | Source — where the data lives in our code | How to verify in a test | Status |
|---|---|---|---|---|---|
| `process_cpu_seconds_total` | counter (`f64`, seconds) | `mode` (`user`/`system`/`self`; `self` is the user+system process total) | `max_app::mem::process_cpu_time`: Linux `getrusage(RUSAGE_SELF)`, Windows `GetProcessTimes` (the no-external-crate `mem.rs` pattern). The sampler adds the delta between two 1 Hz reads | `PR-T-013` `process_metrics_report_cpu_and_memory`: a 30 ms busy loop moves `mode=self`; all three modes are present and `self = user + system` | implemented, tested |
| `process_resident_memory_bytes` | gauge (`u64`, bytes) | — | `max_app::mem::process_memory().rss_kb × 1024`; Linux `/proc/self/status` `VmRSS`, Windows `GetProcessMemoryInfo` `WorkingSetSize` (the P4 soak source) | `PR-T-013`: the gauge is > 0 in every sample | implemented, tested |
| `process_virtual_memory_bytes` | gauge (`u64`, bytes) | — | `max_app::mem::process_memory().virtual_kb × 1024`; Linux `VmSize`, Windows `PagefileUsage`; a platform that reports 0 skips the sample | `PR-T-013`: the gauge is > 0 on Linux/Windows | implemented, tested |
| `system_memory_total_bytes` | gauge (`u64`, bytes) | — | `max_app::mem::system_total_memory_bytes`: Linux `/proc/meminfo` `MemTotal`, Windows `GlobalMemoryStatusEx` `ullTotalPhys`; recorded once at sampler start (constant per run) | `PR-T-013`: the gauge is > 0 | implemented, tested |
| `resource_sample_duration_seconds` | histogram (`f64`, seconds) | — | the sampler's own wall time per sample (`SampleState::sample_once`), with `RESOURCE_SAMPLE_BUCKETS_SECONDS` = 0.05 ms … 10 ms | `PR-T-012` `resource_sample_cost_stays_under_one_millisecond`: median of 100 samples < 1 ms, and the exported bounds equal the catalog's | implemented, tested |
| `net_bytes_total` | counter (`u64`, bytes) | `direction` (`tx`/`rx`) | `max_net::net_stats`: four `AtomicU64` at the ENet choke points — `Host::send` (`enet.rs:407`) and the receive arm of `Host::service` (`enet.rs:357`/`400`). Payload bytes of every channel (TP 00/03, APPL, retransmits, host heartbeats) are counted with the `telemetry` feature; the sampler flushes the delta every second | `PR-T-014` `net_counters_grow_after_a_host_exchange`: a guest↔host TP exchange grows both directions, and the exported counters carry `direction=tx`/`rx`; the exact per-call arithmetic is the `max_net::net_stats` unit test | implemented, tested |
| `net_packets_total` | counter (`u64`) | `direction` (`tx`/`rx`) | the same atomics: one packet per recorded payload; a failed enqueue (destroyed packet) is not counted | the same `PR-T-014` exchange and unit test | implemented, tested |
| `gpu_frame_duration_seconds` | histogram (`f64`, seconds); the `game_tick_duration_seconds` bucket set (0.1 ms … 1 s, §3.1) | `stage` (`present`/`upload`/`fxaa`/`smaa`/`bloom`/`blit`), `timing` (`cpu`/`fence`) | the public `max_render` hook `GpuPresenter::set_frame_stats_hook`/`SdlWindow::set_frame_stats_hook` behind the `max_render/telemetry` feature. `max_app` registers it after the window is created under `--debug-trace`; the presentation reports the CPU-side durations of the stages that ran (SDL3 GPU has no timestamp queries). `timing=fence` exists only in the `gpu_aa --bench` path | `PR-T-020` `gpu_frame_hook_records_the_presentation_stages`: one point per stage, `timing=cpu`, `timing=fence` for a fence-waited frame, the catalog bucket bounds. The GPU-side wiring stays a windowed manual gate (no CI GPU device, the `gpu_aa` precedent) | implemented; histogram tested, GPU path manual |
| `gpu_vram_used_bytes` | gauge (`u64`, bytes) | — | `HdPresenter::stats().total_bytes()` from the public `max_app::hd` API, recorded by `WindowPresentation::present` after a presented frame; pixel-perfect runs have no `HdPresenter`, so the series is absent (not a fake zero) | `PR-T-019` `vram_gauges_match_the_hd_presenter_stats`: the gauge equals `HdStats::total_bytes()`, follows a recorded value, and is absent for a pixel-perfect frame | implemented, tested |
| `gpu_vram_budget_bytes` | gauge (`u64`, bytes) | — | `vram_quota(render_scale)` at the same point: `VRAM_QUOTA_X2_BYTES` = 105 MiB, `VRAM_QUOTA_X4_BYTES` = 420 MiB, 0 at `PixelPerfect` (`max_app/src/hd.rs`) | the same `PR-T-019`: 105 MiB at Hd2, 0 at pixel-perfect | implemented, tested |
| `gpu_utilization_percent` | gauge (`f64`, percent 0–100) | — | **planned** — the optional Windows-only `nvidia-gpu` feature (dynamic `nvml.dll`, `nvmlDeviceGetUtilizationRates`); deferred by the owner (NVML later), not implied by `telemetry` | `PR-T-018` `nvidia_gpu_is_graceful_without_the_driver` — planned with the feature | planned (NVML deferred) |
| `gpu_memory_used_bytes` / `gpu_memory_total_bytes` | gauges (`u64`, bytes) | — | the same NVML feature (`nvmlDeviceGetMemoryInfo`); the in-tree SDL3 API has no VRAM query | the same `PR-T-018` | planned (NVML deferred) |

### 9.1 Cross-check with the canon (Ar9, HR-3.4)

- **Ar9 isolation — observation only**
  ([`test-infrastructure-design.md` §11.3](test-infrastructure-design.md#L553)):
  the sampler is application infrastructure in `max_app` behind the `telemetry`
  feature (default OFF); it reads process/OS state and `max_net` atomics, never
  `GameState`, so nothing enters `snapshot_bytes`/`state_digest`. The net
  counters sit at the transport choke points of `max_net` (infrastructure,
  outside the deterministic core); the flush and the export happen in the
  application layer.
- **HR-3.4 — no wall-clock in the simulation**
  ([`../development/hard-requirements.md`](../development/hard-requirements.md#L85)):
  the CPU-time read and the sampler cadence are wall-clock observers in the
  app/infrastructure layer, never a state-affecting path. Resource metrics
  observe the run, they never feed back into it.
- **CRC neutrality** — `PR-T-015` `resource_metrics_are_crc_neutral`: the same
  seeded scenario with the sampler started and not started yields identical
  `snapshot_bytes`/`state_digest`. The sampler also never blocks the tick
  (`PR-T-021`: no multi-millisecond stall while it samples on its own thread).
  The compile-time half is the feature-off CI lanes; the feature-on lane runs
  against the same scenario.

### 9.2 Resolved questions (owner decisions, 2026-12-06)

1. **CPU-time source** — resolved: manual `getrusage`/`GetProcessTimes`
   (zero new dependencies, the `mem.rs` precedent). `sysinfo` is rejected on
   minimalism and MSRV. The shipped `mode` set is `user`/`system`/`self`, where
   `self` is the process total.
2. **Net counter source** — resolved: wrapper counters at the `Host::send` /
   `Host::service` choke points (payload bytes of every ENet channel, no vendor
   change, unit-testable). The vendored host totals are not used.
3. **`gpu_frame_duration_seconds` in production** — resolved: CPU-side stage
   durations (`timing=cpu`) from the public hook; `timing=fence` stays confined
   to `gpu_aa --bench`. A per-frame fence wait would change pipeline
   synchronization and is not part of the change.
4. **`gpu_utilization_percent`** — deferred: the vendor NVML feature is
   specified (`resource-metrics-design.md` §6) and ships only after the owner's
   go; `PR-T-018` stays planned with it.
5. **The quota source** — resolved: the constants and `HdStats` live in
   `max_app/src/hd.rs`; the window records them through the public API.
