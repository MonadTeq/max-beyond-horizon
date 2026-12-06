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
| `game_tick_duration_seconds` | histogram (`f64`, seconds) | `phase` (`begin`; `orders` planned) | wall time around the public facade: `begin` is the whole `GameUniverse::tick` call ([`universe_lifecycle.rs`](../../game-client/crates/max_core/src/universe/universe_lifecycle.rs#L222)). `orders` is **planned**: the sample exists in `GameUniverse::process_orders` ([`universe_turn.rs`](../../game-client/crates/max_core/src/universe/universe_turn.rs#L144)), but `max_app` never calls that facade method — the application ticks through the internal `GameState::tick` — so no real run emits it yet. Explicit sub-second buckets (§3.1); the `economy`/`end` sub-phases remain planned too | implemented (`begin`); `orders` planned |
| `units_active` | gauge (`u64`) | `team` (`red`/`green`/`blue`/`gray`/`alien`) | re-derived from the unit lists at the end of every facade `tick` and recorded once per team slot ([`universe_lifecycle.rs`](../../game-client/crates/max_core/src/universe/universe_lifecycle.rs#L228)); no `unit_class` attribute in the shipped version | implemented |
| `commands_processed_total` | counter (`u64`) | `type` (the command discriminator, snake_case: `order_unit`/`move_with_path`/`seed`/`state_sync`/`finished_turn`/…), `accepted` (`true`/`false`) | incremented once per command on every command channel: the dispatcher apply/reject path ([`max_core/src/telemetry.rs`](../../game-client/crates/max_core/src/telemetry.rs#L152)), the immediate entry `GameUniverse::apply_now`/`apply_barrier`/`apply_state_sync` ([`universe_commands.rs`](../../game-client/crates/max_core/src/universe/universe_commands.rs#L17)), and the local turn close `GameUniverse::end_local_turn` ([`universe_turn_machine.rs`](../../game-client/crates/max_core/src/universe/universe_turn_machine.rs#L51), `type=finished_turn`). The label is the **command**, not the actor: the shipped counter has no `source` attribute, so there are no `human`/`ai` values | implemented |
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
| `game_tick_duration_seconds` | facade around `GameUniverse::tick` (`begin`) and `GameUniverse::process_orders` (`orders`, called directly by the test) | `phase` | `PR-T-008` `tick_duration_histogram_records_the_begin_and_orders_phases`: the `ManualReader` snapshot has one positive `begin` sample and one positive `orders` sample, each with `phase` as the only attribute and the catalog's explicit bucket bounds (§3.1). `orders` is **planned for the client**: `max_app` ticks through `GameState::tick` and never calls the facade method (§3.2) | implemented (`begin`), `orders` planned, tested via a direct facade call |
| `units_active` | end of every facade `tick`, re-derived from the unit lists | `team` | `PR-T-007` `units_active_gauge_tracks_spawn_and_destruction`: spawn an extra red tank → `red=2`, destroy it → `red=1`, green stays `1` | implemented, tested |
| `commands_processed_total` | the dispatcher apply/reject path, the immediate channel (`apply_now`/`apply_barrier`/`apply_state_sync`) and the local turn close (`end_local_turn`) | `type`, `accepted` | `PR-T-006` `commands_counter_grows_by_n`: 7 submitted seeds → `+7`; the `type`/`accepted` attributes are present. `PR-T-011` `immediate_channel_commands_are_counted`: 3 `apply_now` seeds → `type=seed, accepted=true` `+3`; a rejected `apply_state_sync` → `type=state_sync, accepted=false` `+1`; one `end_local_turn` → `type=finished_turn, accepted=true` `+1`. `type` is the command discriminator only; no `source` attribute, so no `human`/`ai` values | implemented, tested |
| `ai_strategy_switches_total` | `AiPlayer::select_strategy` | `team`, `from`, `to` | `PR-T-009` `strategy_switch_counter_records_the_transition`: a forced `Missiles` selection records one `random → missiles` transition for `red` | implemented, tested |
| `game.tick` span | `GameUniverse::tick` (public facade) | `tick_number`, `active_team` | `PR-T-002` `debug_run_emits_exactly_the_cataloged_spans`: the DEBUG span-name set is exactly `game.tick` + `game.process_orders`, and the tick span has a positive duration | implemented, tested |
| `game.process_orders` span | `GameUniverse::process_orders` (public facade) | `tick_number`, `active_team`, `list_kind` | the same `PR-T-002` span-set gate; no private-method span may appear. The span exists, but `max_app` never calls the facade method, so no client run emits it (§3.2) | implemented, tested via a direct facade call; planned for the client |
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
4. **The tick phase split** — `begin` is implemented (the whole facade `tick`).
   `orders` is **planned**: the facade `GameUniverse::process_orders` records it,
   but `max_app` ticks through the internal `GameState::tick` and never calls the
   facade method (§3.2). `economy` and `end` stay planned until the tick reports
   them; the names are fixed here, not invented per site.

## 9. Resource metrics — CPU / RAM / VRAM / network (planned)

Status: **planned** — the owner-given resource metric set (2026-12-06);
nothing is recorded yet. The names follow the OpenTelemetry/Prometheus
convention of §3 (unit suffix, `_total` counters, `_bytes` gauges) and, per
rule 4 of §2, are fixed here: an implementation reuses them, it does not fork
them. The sampler is application infrastructure — it lives in `max_app`
behind the `telemetry` feature (default OFF,
[`../../game-client/crates/max_app/Cargo.toml`](../../game-client/crates/max_app/Cargo.toml#L101))
and records through the same process-global meter and export path as §3
(§4.1), never inside `max_core` (Ar9, §9.1). The Horizon lobby traffic is out
of scope while the dedicated server is suspended
([`../conventions.md`](../conventions.md#L56)): the network rows cover the
ENet peer-to-peer session only.

| Metric | Type | Attributes | Source — where the data lives in our code | How to verify in a test | Status |
|---|---|---|---|---|---|
| `process_cpu_seconds_total` | counter (`f64`, seconds) | `state` (`user`/`system`; the process-total series the owner calls `self` — the exact value set is §9.2 Q1) | not in the tree yet: no `sysinfo` in the workspace dependency table and no OS CPU-time call. The two candidate sources: the `sysinfo` crate, or platform FFI — `GetProcessTimes` on Windows and `getrusage(RUSAGE_SELF)` on Linux, mirroring the no-external-crate pattern of [`mem.rs`](../../game-client/crates/max_app/src/mem.rs#L1). The read lives in the app-layer sampler; `max_core` stays untouched | a `ManualReader` snapshot after a known busy loop: the counter is monotonic and ≥ the loop duration; the `state` labels are present; the §7 `PR-T-003` neutrality pattern — identical `snapshot_bytes`/`state_digest` with and without the sampler | planned |
| `process_resident_memory_bytes` | gauge (`u64`, bytes) | — | exists: `max_app::mem::process_memory` → `ProcessMemory.rss_kb` in KiB ([`mem.rs`](../../game-client/crates/max_app/src/mem.rs#L13), [#L40](../../game-client/crates/max_app/src/mem.rs#L40)); Linux reads `/proc/self/status` `VmRSS` ([#L51-L62](../../game-client/crates/max_app/src/mem.rs#L51)), Windows — `GetProcessMemoryInfo` `WorkingSetSize` ([#L94-L131](../../game-client/crates/max_app/src/mem.rs#L94)). The soak runner already samples it at the run start/end ([`soak.rs`](../../game-client/crates/max_app/src/soak.rs#L257), [#L363](../../game-client/crates/max_app/src/soak.rs#L363)). The gauge is the same value in bytes (× 1024) | run the sampler once: the gauge equals `process_memory().rss_kb × 1024`, is > 0, and stays flat across N idle ticks (the platform-read hook of [`mem_tests.rs`](../../game-client/crates/max_app/src/mem_tests.rs#L39)) | planned |
| `process_virtual_memory_bytes` | gauge (`u64`, bytes) | — | planned: extend `ProcessMemory` — Linux adds `VmSize` next to `VmRSS` ([`mem.rs`](../../game-client/crates/max_app/src/mem.rs#L56)); Windows `PagefileUsage` is already read into the C struct but not exposed ([#L90](../../game-client/crates/max_app/src/mem.rs#L90)). Platforms without a source keep the `None` fallback ([#L134-L141](../../game-client/crates/max_app/src/mem.rs#L134)) and the gauge is skipped | Linux — equals `VmSize` of `/proc/self/status`; Windows — equals `PagefileUsage`; the skip mirrors the existing `process_memory` fallback | planned |
| `gpu_frame_duration_seconds` | histogram (`f64`, seconds); explicit sub-ms buckets, the §3.1 pattern | `stage` (`present`/`aa`/`bloom`), `scale` (`x2`/`x4`) | the fence-waited bench — the only place that times GPU execution today. `present_offscreen` submits with a fence and waits ([`gpu_present/present.rs`](../../game-client/crates/max_render/src/gpu_present/present.rs#L600)); the bench measures the AA chain as the differential against the no-pass reference ([`examples/gpu_aa/bench.rs`](../../game-client/crates/max_render/examples/gpu_aa/bench.rs#L30)) and the bloom chain as the same-mode on/off differential ([#L109-L166](../../game-client/crates/max_render/examples/gpu_aa/bench.rs#L109)), offscreen and `PresentMode::Immediate` ([`sdl_window/present.rs`](../../game-client/crates/max_render/src/sdl_window/present.rs#L244)). Production `present` deliberately never fence-waits — the next swapchain acquire is the only sync point ([`gpu_present.rs`](../../game-client/crates/max_render/src/gpu_present.rs#L472)) — so a per-frame production sample is a presentation-behavior change (§9.2 Q3). The CPU-side zones ([#L84-L92](../../game-client/crates/max_render/src/gpu_present.rs#L84)) are not the GPU duration | `gpu_aa --bench` stays the manual gate (GPU passes have no CI device, the [`gpu_adapter_tests.rs`](../../game-client/crates/max_render/src/gpu_adapter_tests.rs#L6) precedent); the histogram plumbing — the exported bucket bounds — is unit-tested without a device | planned |
| `gpu_vram_used_bytes` | gauge (`u64`, bytes) | `scale` (`x2`/`x4`; no rows at `pixel_perfect` — no HD layer resident) | exists: `HdPresenter::vram_bytes` → `HdStats::total_bytes` ([`hd.rs`](../../game-client/crates/max_app/src/hd.rs#L565), [#L647](../../game-client/crates/max_app/src/hd.rs#L647), [#L674-L683](../../game-client/crates/max_app/src/hd.rs#L674)): the resident bytes of every decoded HD texture (tiles, sprite index maps, chrome, UI pictures, fonts, the recolor cache). It is the app-side budget accounting, not the driver's live VRAM — SDL3 GPU exposes no memory query, and the bloom transient targets sit outside the quota ([`../development/bloom-design.md`](../development/bloom-design.md#L22)) | build a presenter with a known bank: the gauge equals `stats().total_bytes()` and grows when a bank is added (the quota-assertion precedent [`hd_presentation.rs`](../../game-client/crates/max_app/tests/hd_presentation.rs#L789)) | planned |
| `gpu_vram_budget_bytes` | gauge (`u64`, bytes) | `scale` (`x2`/`x4`; `pixel_perfect` reports 0) | exists: `vram_quota(scale)` ([`hd.rs`](../../game-client/crates/max_app/src/hd.rs#L70)) — `VRAM_QUOTA_X2_BYTES` = 105 MiB ([#L63](../../game-client/crates/max_app/src/hd.rs#L63)), `VRAM_QUOTA_X4_BYTES` = 420 MiB ([#L66](../../game-client/crates/max_app/src/hd.rs#L66)), `0` for `PixelPerfect`. Note: the owner's brief names `max_render` — the constants live in `max_app/src/hd.rs` (§9.2 Q5) | 105 × 1024² at Hd2, 420 × 1024² at Hd4, 0 at PixelPerfect — the exact values [`hd_presentation.rs`](../../game-client/crates/max_app/tests/hd_presentation.rs#L789) already asserts | planned |
| `gpu_utilization_percent` | gauge (`f64`, percent 0–100) | `adapter` (the `GpuAdapterClass` discriminant; bounded) | a **separate vendor option**, not the in-tree sources above: NVML (NVIDIA, Windows/Linux) or ADLX (AMD, Windows-only) SDK queries — vendor SDKs are new build dependencies with their own platform matrix, not in the tree (§9.2 Q4). In-tree SDL3 has no GPU utilization query, so without the vendor option this metric does not exist | a stub vendor interface records a known value → the gauge equals it; a real adapter stays the manual gate | planned (separate option) |
| `net_bytes_total` | counter (`u64`, bytes) | `direction` (`tx`/`rx`) | the ENet counters of `max_net`. The vendored library keeps its own per-host totals — `totalSentData`/`totalReceivedData` ([`vendor/enet/include/enet/enet.h`](../../game-client/crates/max_net/vendor/enet/include/enet/enet.h#L393)) — but the wrapper models `ENetHost` as opaque and does not expose them ([`enet.rs`](../../game-client/crates/max_net/src/enet.rs#L69)); §9.2 Q2 picks the source. The wrapper choke points every byte passes through: `Host::send` ([#L407-L428](../../game-client/crates/max_net/src/enet.rs#L407)) and the `Receive` event of `Host::service` ([#L357-L404](../../game-client/crates/max_net/src/enet.rs#L357), the payload copy at [#L390-L396](../../game-client/crates/max_net/src/enet.rs#L390)). The session sends funnel through `send_packet`/`send_raw`/`send_frame_bytes` ([`session/transport.rs`](../../game-client/crates/max_net/src/session/transport.rs#L282)) — the barrier retransmit included, it calls `send_raw` ([#L306-L314](../../game-client/crates/max_net/src/session/transport.rs#L306)) — and the host relay through `send_frame`/`send_to_verified` ([`host/session.rs`](../../game-client/crates/max_net/src/host/session.rs#L336), [#L390-L404](../../game-client/crates/max_net/src/host/session.rs#L390)); the receive drains are the session pump ([`transport.rs`](../../game-client/crates/max_net/src/session/transport.rs#L223)) and the host pump ([`host/session.rs`](../../game-client/crates/max_net/src/host/session.rs#L142)). Choke-point bytes are the **application payload** bytes (ENet headers stay inside the C library); the vendored totals are the UDP **wire** bytes. One direction attribute only — the TP handshake and the APPL frames share the counters (bounded cardinality, the §3 note) | a loopback pair (the raw-client pattern of [`host_tests.rs`](../../game-client/crates/max_net/src/host_tests.rs#L142)) sends N known frames: the sender's `tx` grows by the sum of the payload lengths, the receiver's `rx` by the same sum; a forced barrier retransmit adds one more `tx` sample | planned |
| `net_packets_total` | counter (`u64`) | `direction` (`tx`/`rx`) | the same source: the vendored `totalSentPackets`/`totalReceivedPackets` ([`enet.h`](../../game-client/crates/max_net/vendor/enet/include/enet/enet.h#L394)), or +1 per successful `Host::send` call (a failed enqueue destroys the packet and returns the error at [`enet.rs`](../../game-client/crates/max_net/src/enet.rs#L420)) and +1 per `Receive` event; retransmits count as new sends | the same loopback scenario — `tx` +N and `rx` +N for N frames; the barrier retransmit increments `tx` once more | planned |

### 9.1 Cross-check with the canon (Ar9, HR-3.4)

- **Ar9 isolation — public methods, observation only**
  ([`test-infrastructure-design.md` §11.3](test-infrastructure-design.md#L553)):
  the resource sampler is application infrastructure in `max_app` behind the
  `telemetry` feature (default OFF); it reads process/OS state, never
  `GameState`, so nothing enters `snapshot_bytes`/`state_digest`. The net
  counters sit at the transport choke points of `max_net` (infrastructure,
  outside the deterministic core); whether the private choke points satisfy
  the "public methods only" letter is §9.2 Q2.
- **HR-3.4 — no wall-clock in the simulation**
  ([`../development/hard-requirements.md`](../development/hard-requirements.md#L85)):
  the CPU-time read and the sampler cadence are wall-clock observers in the
  app/infrastructure layer, never a state-affecting path; the fence timing
  exists only in the bench (presentation). Resource metrics observe the run,
  they never feed back into it — the simulation is not modified.
- **CRC neutrality** — the §7 `PR-T-003` pattern extends: the same seeded
  scenario with and without the resource sampler must yield identical
  `snapshot_bytes`/`state_digest`. The `PR-T` ids of the rows above are
  assigned in [`property-registry.md`](property-registry.md#L248) when the
  wave lands, continuing from `PR-T-011`.

### 9.2 Open questions to the Architect

1. **CPU-time source** — `sysinfo` (one cross-platform crate; a new dependency
   against the `mem.rs` "no external crates" precedent and the Ar9/D13
   dependency confinement) or platform FFI (`GetProcessTimes` /
   `getrusage(RUSAGE_SELF)`, zero dependencies, two platform modules, the
   `mem.rs` precedent)? And the exact `state` set: Prometheus ships
   `process_cpu_seconds_total` with `mode=user|system`; the owner named `self`
   as the third series — keep `self` as the process total, or drop it?
2. **Net counter source** — the vendored ENet host totals (wire bytes +
   packets, [`enet.h`](../../game-client/crates/max_net/vendor/enet/include/enet/enet.h#L393),
   a C accessor in the vendored library + a sampler in the tokio loop) or
   wrapper counters at the `Host::send`/`Host::service` choke points (payload
   bytes + packets, no vendor change, unit-testable)? Both instrument inside
   `max_net`'s private transport code — confirm that the Ar9 "public methods
   only" rule binds the core facade and not the transport wrapper, or require
   a public stats accessor.
3. **`gpu_frame_duration_seconds` in production** — a per-frame fence wait
   changes presentation behavior (the loop blocks on the GPU). Is the metric
   fed by the bench only, or may a telemetry/bench build sample with a fence
   (a presentation-only change, default OFF)?
4. **`gpu_utilization_percent`** — the vendor SDK (NVML/ADLX) as a separate
   optional feature, default OFF; which vendor first, and is the vendor
   dependency/platform matrix acceptable for the base build graph?
5. **The quota source** — the owner's brief names `max_render` for the
   105/420 MiB quotas; the constants (and `HdStats`) live in
   `max_app/src/hd.rs`. Confirm the catalog cites `max_app`.
