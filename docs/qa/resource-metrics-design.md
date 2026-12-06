# Resource metrics design — Ar10

> Status: **ACCEPTED v1.0** (Architect, DeepSeek v4 Pro; 2026-12-06). Scope:
> the resource arm of the telemetry program — process CPU/RAM, wire-level
> network counters, VRAM and GPU frame timings, and the optional vendor GPU
> utilization. This is Ar10 of the Ar-series; Ar1–Ar9 live in
> [`test-infrastructure-design.md`](test-infrastructure-design.md), whose
> §11 (telemetry placement, optionality, CRC neutrality) this document
> extends and never contradicts.
>
> Canon: [`../development/hard-requirements.md`](../development/hard-requirements.md)
> (HR-1.x, HR-2.2, HR-3.4, HR-4.3, HR-5.3), the telemetry contract of
> [`telemetry-catalog.md`](telemetry-catalog.md) §2–§6,
> [`../development/profiling.md`](../development/profiling.md),
> [`../development/gpu-aa-design.md`](../development/gpu-aa-design.md),
> [`../development/bloom-design.md`](../development/bloom-design.md).

## 1. Summary

1. **Process CPU/RAM — manual, not sysinfo (R2).** The project already
   measures RSS by hand in [`max_app::mem`](../../game-client/crates/max_app/src/mem.rs#L40)
   (Linux `/proc/self/status`, Windows `GetProcessMemoryInfo`) with **zero
   crates**. Ar10 extends that pattern with process CPU time (Linux
   `getrusage`, Windows `GetProcessTimes`) and total system RAM — no new
   dependency. `sysinfo` is rejected: 0.39+ requires rustc 1.95 while the
   workspace is pinned to 1.94.0, and the newest compatible line (0.38) is
   already stale against 0.40 (§3.3).
2. **Network counters — atomics in `max_net`, flush in `max_app` (R5).**
   Two `AtomicU64` pairs at the ENet choke points
   ([`enet.rs:407`](../../game-client/crates/max_net/src/enet.rs#L407) send,
   [`enet.rs:357`](../../game-client/crates/max_net/src/enet.rs#L357) receive)
   count every wire byte and packet of both the host and the session paths.
   The telemetry layer of `max_app` flushes them into counters every sample.
   `max_core` is not touched (§4).
3. **VRAM — the existing public point (R7).**
   [`HdPresenter::stats()`](../../game-client/crates/max_app/src/hd.rs#L529) →
   [`HdStats::total_bytes()`](../../game-client/crates/max_app/src/hd.rs#L676)
   and [`vram_quota()`](../../game-client/crates/max_app/src/hd.rs#L70) are
   public `max_app::hd` API; the render path records two gauges after each HD
   frame. No private structure is opened (§5.1).
4. **GPU frame timings — a public hook, not private access (R8).**
   `max_render` exposes `set_frame_stats_hook` on `GpuPresenter`/`SdlWindow`
   behind a new `telemetry` feature; the hook reports the stage durations the
   presentation already traces (`upload`/`fxaa`/`bloom`/`blit`/`present`).
   The default run stays byte-identical: no hook, no timing (§5.2–§5.3).
5. **Vendor GPU utilization — deferred, specified (R4).** An optional,
   Windows-only feature `nvidia-gpu` that dynamically loads `nvml.dll`;
   NVIDIA only, AMD/Intel planned, graceful "unavailable" on every
   shortfall (§6).
6. **The sampler (R6).** One `std::thread` in `max_app::resource_metrics`,
   started only under `--debug-trace`, interval 1 s; it reads OS counters
   and the `max_net` atomics and records gauges/counters. It never touches
   simulation state and never blocks the tick; the sample cost is budgeted
   under 1 ms and **measured** (§7, HR-5.3).
7. **CRC neutrality.** Everything is observation-only and compiled behind
   features; the same seeded scenario with the sampler on vs off must yield
   equal `snapshot_bytes` (gate `PR-T-015`, §9).
8. **Dashboard.** Four new panels — process CPU, RAM, VRAM, network — plus
   GPU frame and sample-cost panels in
   [`max-game.json`](../../game-observability/telemetry/grafana/dashboards/max-game.json)
   with the PromQL of §10.

## 2. Decision summary (for the owner)

| № | Decision | Choice |
|---|---|---|
| R1 | Where the design lives | a new `docs/qa/resource-metrics-design.md` (Ar10). A section in `test-infrastructure-design.md` would push it over 800 lines (HR-2.2) |
| R2 | Process CPU/RAM source | **manual OS reads** (the `max_app::mem` precedent), zero new dependencies; `sysinfo` rejected on minimalism + MSRV (§3.1–§3.3) |
| R3 | Process scope | process CPU time (cores used) + RSS + system total RAM; no system-wide CPU % in v1 (§3.2, fork F4) |
| R4 | Vendor GPU utilization | **deferred**: the optional feature `nvidia-gpu` (Windows-only, dynamic `nvml.dll`) is specified now, implemented only after the owner's go (§6, fork F1) |
| R5 | Net counters | `AtomicU64` in `max_net` at the ENet choke points; flushed into counters by `max_app::resource_metrics`; `max_core` untouched (§4) |
| R6 | Sampler | 1 s interval, a dedicated `std::thread` in `max_app`, only under `--debug-trace`; sample budget < 1 ms, measured by `PR-T-012` (§7, fork F2) |
| R7 | VRAM | public `HdStats`/`vram_quota` API; gauges recorded on the render path, not by the sampler (§5.1) |
| R8 | GPU frame | public hook `set_frame_stats_hook` behind the `telemetry` feature; stages = the existing tracy zones; `timing=cpu` normally, `fence` only in bench mode (§5.2–§5.3, fork F5) |
| R9 | Metric names | §8 is the catalog contract; the Analyst records the rows in `telemetry-catalog.md` §3/§6 as `planned` in the implementation change (Ar6/D9) |
| R10 | Dashboard | four resource panels + GPU-frame + sample-cost in `max-game.json` per the §10 PromQL (SRE change) |

## 3. Ar10.1 — process CPU/RAM: manual, not sysinfo

### 3.1 The decision (R2)

The manual path wins on **minimalism on every axis**:

- **Dependencies:** zero. The `telemetry` feature already carries the
  OpenTelemetry stack; adding a process-metrics crate would be a second
  dependency wave for two numbers. `max_app` already proves the pattern:
  [`mem.rs`](../../game-client/crates/max_app/src/mem.rs) reads RSS with
  plain std (Linux `/proc/self/status` `VmRSS`/`VmHWM`;
  [`mem.rs#L51`](../../game-client/crates/max_app/src/mem.rs#L51)) and one
  `psapi` extern block ([`mem.rs#L72`](../../game-client/crates/max_app/src/mem.rs#L72)),
  each `unsafe` call documented per HR-3.5.
- **Code:** ≈ 60 new lines — a `ProcessCpuTime` reader plus a system-total
  reader, both in the `platform` style of `mem.rs`. No struct, no trait, no
  new module hierarchy.
- **Interfaces:** `GetProcessTimes`/`GetProcessMemoryInfo`/
  `GlobalMemoryStatusEx` (Windows) and `getrusage`/`/proc/self/status`/
  `/proc/meminfo` (Linux) are decades-old, frozen interfaces that never
  churn.
- **Maintenance:** the read is feature-gated (`telemetry`, default OFF), so
  it is exercised only in the measurement build and the telemetry lane —
  the same confinement the whole exporter stack enjoys.

RSS is **not re-implemented**: the sampler reuses
[`process_memory()`](../../game-client/crates/max_app/src/mem.rs#L40) and
multiplies `rss_kb` by 1024 for the bytes gauge. New code: process CPU time
and system total RAM only.

### 3.2 The manual surface

| Signal | Windows (extern `system`) | Linux (std + one extern) |
|---|---|---|
| Process CPU time | `GetProcessTimes` (kernel32): user + kernel `FILETIME` in 100 ns units | `getrusage(RUSAGE_SELF)`: `ru_utime` + `ru_stime` timevals in µs |
| Process RSS | existing [`mem.rs`](../../game-client/crates/max_app/src/mem.rs) (psapi) | existing [`mem.rs`](../../game-client/crates/max_app/src/mem.rs) (`VmRSS`) |
| System total RAM | `GlobalMemoryStatusEx` (kernel32): `ullTotalPhys` | `/proc/meminfo` `MemTotal` (the `mem.rs` parse style) |

CPU utilization is **derived, never computed in-process**: the sampler
records the delta of CPU seconds since the previous sample into the
`process_cpu_seconds_total` counter; Prometheus computes
`rate(process_cpu_seconds_total[1m])` = cores used (§10). No division by
the core count, no platform-specific percentage code.

### 3.3 Why `sysinfo` lost (the MSRV facts)

- The current `sysinfo` (0.40.x) declares MSRV **1.95**; 0.39.6 also
  requires rustc 1.95 (see the upstream changelog,
  <https://github.com/guillaumegomez/sysinfo/blob/master/CHANGELOG.md>).
  The workspace is pinned to **1.94.0**
  ([`rust-toolchain.toml`](../../rust-toolchain.toml)), so 0.39+ is
  unbuildable here.
- The newest compatible line is **0.38.x** (0.37.0 raised MSRV to 1.88,
  which fits; 0.38.4 is the last release Fedora ships before the 1.95
  jump). Pinning a two-minor-old line of a dev-only feature is exactly the
  kind of debt the workspace avoids (the tonic feature pinning note of
  [`max_net/Cargo.toml`](../../game-client/crates/max_net/Cargo.toml)).
- What `sysinfo` would buy — system-wide CPU %, one-stop refresh — is out
  of scope for v1 (R3); the manual path covers every metric of §8.

If the owner overrides R2 (fork F3), the version to pin is
`sysinfo = { version = "=0.38", default-features = false }` (no
`multithread`: the sampler owns its refresh thread), verified with
`cargo +1.94.0 check --features telemetry` at implementation.

## 4. Ar10.2 — network counters: `max_net` atomics, `max_app` flush

### 4.1 Where the counters live (R5)

The owner named the wrapper layer — here is the exact map, with the
Architect's ruling: count at the **ENet choke points**, because every
wrapper funnels through them.

| Layer | Site | File:line | Role |
|---|---|---|---|
| ENet choke (decision) | `Host::send` | [`enet.rs#L407`](../../game-client/crates/max_net/src/enet.rs#L407) | every payload enqueued by host **and** session |
| ENet choke (decision) | `Host::service` (RECEIVE arm) | [`enet.rs#L357`](../../game-client/crates/max_net/src/enet.rs#L357), payload at [`enet.rs#L400`](../../game-client/crates/max_net/src/enet.rs#L400) | every payload received by host **and** session |
| Host wrapper (context) | `send_frame` / `send_to_verified` / `pump` | [`host/session.rs#L336`](../../game-client/crates/max_net/src/host/session.rs#L336), [`#L390`](../../game-client/crates/max_net/src/host/session.rs#L390), [`#L144`](../../game-client/crates/max_net/src/host/session.rs#L144) | APPL relay, heartbeat 55, TP — all end in `Host::send`/`service` |
| Session wrapper (context) | `send_raw` / `send_frame_bytes` / service loop | [`session/transport.rs#L290`](../../game-client/crates/max_net/src/session/transport.rs#L290), [`#L299`](../../game-client/crates/max_net/src/session/transport.rs#L299), [`#L225`](../../game-client/crates/max_net/src/session/transport.rs#L225) | guest sends, barrier retransmits, TP — all end in `Host::send`/`service` |

Two call sites cover **all** traffic: APPL frames, transport packets 55/56,
retransmits and heartbeats. Counting at the session wrappers instead would
need six sites and would still miss the host relay — so the choke points
are the single source of truth for **wire-level** bytes and packets.

### 4.2 The mechanism

- New module `max_net/src/net_stats.rs` (≈ 60 lines): four
  `AtomicU64` (`bytes_sent`, `packets_sent`, `bytes_received`,
  `packets_received`) behind the new feature `telemetry` of `max_net`
  (`telemetry = []`, forwarded from `max_app/telemetry` — the `max_core/
  telemetry` symmetry).
- The call sites in `enet.rs` stay **unconditional**: without the feature
  `record_sent`/`record_received` are `#[inline]` no-ops, so a default
  build compiles to today's code. With the feature, one `Relaxed` add per
  payload — nanoseconds, on the network path only.
- `max_net` gains **no** OpenTelemetry dependency: `net_stats` exposes a
  plain `totals() -> NetTotals` snapshot. The gauge-flush lives in
  `max_app::resource_metrics` (§7): the sampler reads `totals()`, keeps the
  previous snapshot and adds the deltas into
  `net_bytes_sent_total` / `net_packets_sent_total` / … — exactly the
  "atomic counters + flush in the telemetry layer" split the owner asked
  for. `max_core` is not involved.
- `check_maxnet_boundary.sh` is unaffected: `net_stats` imports nothing
  from `max_core`.

## 5. Ar10.3 — VRAM and the GPU frame hook

### 5.1 VRAM — the public point (R7)

The renderer already collects the quota-accounted `HdStats`; the public
surface is complete and is the only one used:

| Value | Public API | File:line |
|---|---|---|
| resident HD bytes | `HdPresenter::stats()` → `HdStats::total_bytes()` | [`hd.rs#L529`](../../game-client/crates/max_app/src/hd.rs#L529), [`hd.rs#L676`](../../game-client/crates/max_app/src/hd.rs#L676) |
| the §R7 quota | `vram_quota(scale)` | [`hd.rs#L70`](../../game-client/crates/max_app/src/hd.rs#L70) |

Recording point: the end of the window presentation
([`window.rs#L553`](../../game-client/crates/max_app/src/window.rs#L553)),
where `self.hd` and `self.render_scale` are both in scope — one
`#[cfg(feature = "telemetry")]` call records `game_vram_bytes` and
`game_vram_quota_bytes`. Pixel-perfect runs have no `HdPresenter`: the
`game_vram_bytes` series is then simply absent (honest "not loaded", not a
fake zero). No `max_render` change, no private field opened — the window
layer of `max_app` is the application that owns the telemetry.

### 5.2 The GPU frame hook (R8)

`max_render` must not depend on the exporter, and the telemetry layer must
not reach into `GpuPresenter`'s private fields. The seam is a **public
hook**:

```rust
// max_render::gpu_present (behind the new feature `telemetry` of max_render)
pub struct GpuFrameStats {
    pub stages: &'static [(&'static str, f64)], // seconds
    pub fence_waited: bool,
}

impl GpuPresenter {
    /// Observation only: `None` (the default) means zero timing code runs.
    pub fn set_frame_stats_hook(&mut self, hook: Option<Arc<dyn Fn(GpuFrameStats) + Send + Sync>>);
}

impl SdlWindow {
    /// Forwards to the GPU backend's presenter; a no-op on the Canvas path.
    pub fn set_frame_stats_hook(&mut self, hook: Option<Arc<dyn Fn(GpuFrameStats) + Send + Sync>>);
}
```

- The stages are the presentation zones that already exist
  ([`gpu_present.rs#L84`](../../game-client/crates/max_render/src/gpu_present.rs#L84)):
  `upload` ([`present.rs#L420`](../../game-client/crates/max_render/src/gpu_present/present.rs#L420)),
  `fxaa` ([`present.rs#L480`](../../game-client/crates/max_render/src/gpu_present/present.rs#L480)),
  `bloom` ([`glow.rs#L79`](../../game-client/crates/max_render/src/gpu_present/glow.rs#L79)),
  `blit` ([`present.rs#L561`](../../game-client/crates/max_render/src/gpu_present/present.rs#L561)),
  plus the whole `present`. Only the stages that ran that frame are
  reported — a bounded attribute set, never per-asset values.
- With the hook unset, the timing code is compiled out of the hot path
  (`None` check only). A default or `telemetry` build **without**
  `--debug-trace` never registers a hook, so the presentation behaves
  exactly as today.
- `max_app` registers the hook (when `--debug-trace`) right after the
  window is created; the callback records the
  `gpu_frame_duration_seconds` histogram with `stage` and `timing`
  attributes (§8). The Canvas path has no GPU stages — no hook, no series.
- The hook is independent of `profile-tracy`: tracy zones stay tracy,
  the hook is the OTel side of the same stage boundaries.

### 5.3 Honesty: CPU-side vs fence-waited timings

SDL3 GPU exposes **no GPU timestamp queries**, so a production frame cannot
be timed on the GPU without a fence wait; the codebase documents this at
[`gpu_present.rs#L87`](../../game-client/crates/max_render/src/gpu_present.rs#L87).
Consequences, stated plainly in the catalog rows:

- `timing=cpu` — the default: `Instant` around command recording and
  submission (what the tracy zones measure today).
- `timing=fence` — only the bench path
  ([`set_wait_for_gpu`](../../game-client/crates/max_render/src/gpu_present.rs#L477),
  the fence wait at [`present.rs#L603`](../../game-client/crates/max_render/src/gpu_present/present.rs#L603)):
  the frame duration includes the GPU execution. A production run does not
  wait for fences — adding a per-frame wait would change the pipeline
  synchronization and is **not** part of this design (fork F5).

VRAM and frame-rate observations are unaffected by this split: they are
real regardless of the timing mode.

## 6. Ar10.4 — vendor GPU utilization: optional `nvidia-gpu` (R4)

- **Feature:** `nvidia-gpu`, optional in `max_app`, **default OFF**, and
  **not** implied by `telemetry` — the owner opts in explicitly
  (`cargo build -p max_app --features telemetry,nvidia-gpu`). Windows-only:
  a `cfg(not(windows))` build compiles the feature as "unavailable"
  (the `--tracy` message pattern), never a build error.
- **Mechanism:** dynamic loading — `LoadLibraryW("nvml.dll")` +
  `GetProcAddress` for `nvmlInit_v2`, `nvmlDeviceGetHandleByIndex_v2`,
  `nvmlDeviceGetUtilizationRates`, `nvmlDeviceGetMemoryInfo`. No build-time
  dependency, no NVIDIA SDK vendored, no NVIDIA binaries redistributed;
  the extern table follows the `mem.rs` discipline (every call site carries
  its HR-3.5 safety invariant).
- **Metrics** (§8): `gpu_utilization_percent` (gauge, f64),
  `gpu_memory_used_bytes`, `gpu_memory_total_bytes` (gauges, u64) — sampled
  by the same 1 s thread (§7), two NVML calls per sample.
- **Caveats (all documented in the catalog row):**
  1. **NVIDIA only.** AMD (ADLX) and Intel are **planned**, not covered.
  2. **Shortfalls are graceful.** No `nvml.dll`, no NVIDIA device, a
     headless/virtualized session (WDDM/vGPU), or an NVML permission
     failure (the nvidia-smi "Insufficient Permissions"/DRM cases) → the
     sampler marks the feature unavailable, logs one line, exports
     nothing. A missing driver is a fact, not an error.
  3. **DRM/undercount.** NVML utilization is the driver's sampling; it can
     under-report short bursts and reads 0 on some hybrid-GPU setups.
- **Ordering (fork F1):** the VRAM and frame metrics of §5 ship first;
  `nvidia-gpu` lands only after the owner's explicit go, as its own
  Conventional commit.

## 7. Ar10.5 — the sampler: frequency, thread, budget

### 7.1 Thread and lifetime (R6)

- New module `max_app/src/resource_metrics.rs` (next to `telemetry.rs`,
  declared in [`lib.rs`](../../game-client/crates/max_app/src/lib.rs); no
  file is moved, so every existing link to `telemetry.rs` stays valid).
- `Sampler::start(interval)` spawns one `std::thread` (park/`park_timeout`,
  no Tokio dependency) **only** when `max_app::telemetry::init` succeeds
  under `--debug-trace` — the same single init call site as Ar9
  ([`main.rs#L303`](../../game-client/crates/max_app/src/main.rs#L303)).
  Without the flag: no thread, no reads, no socket.
- The handle lands in `TelemetryGuard`
  ([`telemetry.rs#L106`](../../game-client/crates/max_app/src/telemetry.rs#L106));
  its `Drop` sets the stop flag, unparks and joins the thread **before**
  the meter provider is shut down — a sample can never race the shutdown.
- Interval: **1 s** (`RESOURCE_SAMPLE_INTERVAL_MS = 1000`, a const; fork
  F2 for the owner).
- Each sample: read process CPU time (RSS/sys-total every sample too — the
  reads are µs-cheap), read the `max_net` totals, add the deltas to the
  counters, record the gauges, and record the sample's own duration into
  `resource_sample_duration_seconds` (the self-measuring budget, §7.2).
  The VRAM/GPU gauges are **not** read here — they are recorded by the
  render path (§5), because `WindowPresentation` is not shared with the
  sampler thread.

### 7.2 The budget: < 1 ms, measured (HR-5.3)

The sample cost is a **requirement with a measurement**, not a claim:

- `resource_sample_duration_seconds` (histogram, µs-scale buckets
  0.05 ms … 10 ms) is exported with every sample — the budget is visible
  in the dashboard panel of §10.
- Gate `PR-T-012` (category `telemetry`): the **median** of 100 samples
  must stay under **1 ms** on the CI runner. Median, not max — a CI
  deschedule spike must not flake the gate; a regression shifts the
  median. The same gate re-runs with `--features telemetry,nvidia-gpu` on
  Windows dev machines (the two NVML calls join the budget).
- "Does not block the tick": the sampler touches only its own
  `ProcessCpuTime` state and `Relaxed`/`Acquire` atomics — no mutex, no
  channel shared with the app loop; the OTLP upload itself happens on the
  SDK's own periodic reader thread, never on the sampler or the tick.
  The sysinfo alternative is held to the same rule if F3 flips: every
  `refresh_*` call happens on the sampler thread, never inside the tick.

### 7.3 Optionality matrix

| Build | `--debug-trace` | What runs |
|---|---|---|
| no `telemetry` | — | nothing (today's behavior) |
| `telemetry` | off | nothing (today's behavior) |
| `telemetry` | on | OTLP + spans + the sampler |
| `telemetry` + `nvidia-gpu` (Windows) | on | the above + 2 NVML calls/sample |

## 8. Ar10.6 — the metric contract (R9)

The names below are the Ar10 contract. They enter
[`telemetry-catalog.md`](telemetry-catalog.md) §3/§6 as `planned` rows in
the same change that implements them (Ar6/D9: a name change updates the
canon and the locks together); until then they are defined **only here**,
and the property rows reference §8 of this document. OpenTelemetry
naming: unit suffix, `_total` for counters.

| Metric | Type | Attributes | Semantics / update point | Status |
|---|---|---|---|---|
| `process_cpu_seconds_total` | counter (f64) | — | Δ of process user+system CPU time, 1 Hz on the sampler thread (§3.2) | planned (`PR-T-013`) |
| `process_rss_bytes` | gauge (u64) | — | `mem::process_memory().rss_kb × 1024`, 1 Hz | planned (`PR-T-013`) |
| `system_memory_total_bytes` | gauge (u64) | — | total physical RAM, recorded at sampler start (constant per run) | planned |
| `resource_sample_duration_seconds` | histogram (f64) | — | the sampler's own wall time per sample; µs buckets (§7.2) | planned (`PR-T-012`) |
| `net_bytes_sent_total` / `net_bytes_received_total` | counters (u64) | — | flushed from `max_net::net_stats` every sample; wire-level, all channels (§4) | planned (`PR-T-014`) |
| `net_packets_sent_total` / `net_packets_received_total` | counters (u64) | — | the same flush, packet counts | planned (`PR-T-014`) |
| `game_vram_bytes` | gauge (u64) | — | `HdStats::total_bytes()` after each HD present (`window.rs#L553`); absent in pixel-perfect/headless | planned |
| `game_vram_quota_bytes` | gauge (u64) | — | `vram_quota(scale)` at the same point | planned |
| `gpu_frame_duration_seconds` | histogram (f64) | `stage` (`present`/`upload`/`fxaa`/`bloom`/`blit`), `timing` (`cpu`/`fence`) | the §5.2 hook, once per presented frame; the `game_tick_duration_seconds` bucket set (0.1 ms … 1 s, `+Inf` tail) | planned (windowed manual gate, the `gpu_aa` precedent) |
| `gpu_utilization_percent` | gauge (f64) | — | NVML utilization, 1 Hz; feature `nvidia-gpu`, Windows-only (§6) | planned (`PR-T-018`) |
| `gpu_memory_used_bytes` / `gpu_memory_total_bytes` | gauges (u64) | — | NVML memory info, 1 Hz; the same feature | planned (`PR-T-018`) |

Every attribute set is bounded (fixed stage names, no unit/team values) —
cardinality stays flat during a match, per the catalog's A8 rule.

## 9. Ar10.7 — CRC neutrality and the gates

Everything in Ar10 is observation-only and behind features:

1. **Compile-time:** the counters (max_net), the hook (max_render) and the
   sampler (max_app) exist only under the `telemetry` feature (default
   OFF); the `nvidia-gpu` arm is its own feature on top.
2. **Run-time:** no sampler, no hook and no recording without
   `--debug-trace` (§7.3); nothing reads or writes simulation state —
   OS counters and network byte counts only. Wall-clock `Instant` usage
   is confined to the sampler and the render hook, never in `GameState`
   (HR-3.4, the Ar9 line).
3. **The gate (`PR-T-015`)** — the `PR-T-003` pattern of
   [`telemetry-catalog.md` §7](telemetry-catalog.md#L170): the same seeded
   scenario twice in one `telemetry` build — sampler started vs not
   started — must yield equal `snapshot_bytes` and `state_digest`. The
   compile-time half is the existing digest gates of the CI lanes running
   the feature-off build; the telemetry lane runs the feature-on build
   against the same scenario and asserts the identical digest.

The full gate set (category `telemetry`,
[`max_app/tests/telemetry.rs`](../../game-client/crates/max_app/tests/telemetry.rs)):

| Id | Gate | Asserts |
|---|---|---|
| `PR-T-012` | `resource_sample_cost_under_1ms` | median of 100 samples < 1 ms (§7.2) |
| `PR-T-013` | `process_metrics_sampled_once_per_interval` | after one interval the `ManualReader` snapshot has `process_rss_bytes > 0` and a non-negative `process_cpu_seconds_total` delta |
| `PR-T-014` | `net_counters_count_wire_bytes` | `max_net` unit test: N sends of `k` bytes → `bytes_sent = N·k`, `packets_sent = N`; a served receive round-trip counts the payload |
| `PR-T-015` | `resource_metrics_are_crc_neutral` | §9.3, sampler on vs off → equal `snapshot_bytes` |
| `PR-T-016` | `sampler_starts_only_under_debug_trace` | `init(None)` → `resource_metrics::is_running() == false` and no thread |
| `PR-T-017` | `otlp_export_carries_resource_metrics` | the `PR-T-004` local receiver sees `process_rss_bytes` and `net_bytes_sent_total` in the `/v1/metrics` body |
| `PR-T-018` | `nvidia_gpu_is_graceful_without_the_driver` | `#[cfg(feature = "nvidia-gpu")]`; without `nvml.dll` the sampler marks unavailable, exports nothing, run continues |

## 10. Ar10.8 — dashboard panels (R10)

New panels in
[`max-game.json`](../../game-observability/telemetry/grafana/dashboards/max-game.json)
(next to the four existing ones), documented in the "What the dashboard
shows" table of
[`../../game-observability/telemetry/README.md`](../../game-observability/telemetry/README.md):

| Panel | PromQL |
|---|---|
| Process CPU (cores) | `sum(rate(process_cpu_seconds_total[$__rate_interval]))` |
| Process RAM | `process_rss_bytes / 1048576` (MiB) |
| RAM of total | `100 * process_rss_bytes / system_memory_total_bytes` |
| VRAM (resident HD) | `game_vram_bytes / 1048576` (MiB) |
| VRAM of quota | `100 * game_vram_bytes / game_vram_quota_bytes` |
| Network bytes (sent/received) | `sum(rate(net_bytes_sent_total[$__rate_interval]))` and `sum(rate(net_bytes_received_total[$__rate_interval]))` |
| Network packets | `sum(rate(net_packets_sent_total[$__rate_interval]))` and `sum(rate(net_packets_received_total[$__rate_interval]))` |
| GPU frame p95 | `histogram_quantile(0.95, sum by (le, stage, timing) (rate(gpu_frame_duration_seconds_bucket[$__rate_interval])))` |
| Sampler cost p95 | `histogram_quantile(0.95, sum by (le) (rate(resource_sample_duration_seconds_bucket[$__rate_interval])))` |
| GPU utilization (nvidia-gpu) | `gpu_utilization_percent` |

Both pushed series carry the same `job` (the resource attribute
[`SERVICE_NAME`](../../game-client/crates/max_app/src/telemetry.rs#L41)),
so the `rss / total` division matches on labels as written. Headless runs
emit no VRAM/GPU series — the panels show "no data" honestly (the existing
README states the same for the four catalog metrics without
`--debug-trace`).

## 11. Gates checklist (this document)

- [x] EN, UTF-8 without BOM, no mojibake; typographic `—`/`→`/`×`/`§` in prose (HR-1.1–HR-1.4).
- [x] At most 800 lines (HR-2.2).
- [x] All links resolve (every `file:line` was read against this checkout; HR-4.3).
- [x] One commit, Conventional Commits, EN imperative (HR-4.4/HR-5.4).
- [x] The canon re-checked: test-infrastructure-design.md §11, telemetry-catalog.md, hard-requirements.md, test-organization.md.
- [ ] Implementation steps (Developer/QA/SRE, one Conventional commit each): §3 reader + sampler (§7), §4 `net_stats`, §5 hook + gauges, §8 catalog rows + `PR-T-012`–`PR-T-018`, §10 dashboard JSON + README.

## 12. Open forks for the owner

1. **NVML now or later (R4).** Recommendation: ship the VRAM/frame
   metrics first; `nvidia-gpu` is specified (§6) and lands as a separate
   feature when the owner needs real GPU utilization — it is NVIDIA-only,
   Windows-only and depends on the driver's honesty.
2. **Sample frequency (R6).** 1 s is the proposed default
   (`RESOURCE_SAMPLE_INTERVAL_MS`); the alternatives are 2 s or 5 s for
   very long soak runs. Confirm 1 s.
3. **sysinfo vs manual (R2).** The design chooses the manual path on
   minimalism + MSRV (§3.3); if the owner prefers the vendor crate, the
   pin is `sysinfo = "=0.38"` and §3.3 stands as the record.
4. **Process-scope (R3).** No system-wide CPU % in v1 (the dashboard
   shows the process's cores used). Extending to system-wide costs the
   `sysinfo` choice of fork F3 or extra manual readers — confirm the
   process-only scope.
5. **GPU-true frame timings (R8).** Production frames export CPU-side
   stage durations; fence-waited (`timing=fence`) numbers exist only in
   `gpu_aa --bench`. A live per-frame fence wait is a pipeline
   synchronization change and needs its own decision — do not ask for it
   implicitly.
6. **Wire-level vs APPL-level net counting (R5).** The counters count
   every ENet byte (TP/heartbeat/retransmits included). If the owner wants
   game-payload-only numbers, the counters move to the session-layer
   wrappers of §4.1 — more sites, smaller totals, same mechanism.
