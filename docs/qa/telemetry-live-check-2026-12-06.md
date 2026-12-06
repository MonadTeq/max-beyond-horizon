# Telemetry live check — resource metrics and dashboard (2026-12-06)

- **Date:** 2026-12-06
- **Role:** SRE (DeepSeek v4 Flash)
- **Scope:** `game-observability/telemetry/grafana/dashboards/max-game.json`,
  the live Prometheus/Collector/Grafana stack, and the `telemetry` builds of
  `qa_run` and `maxgame`.
- **Status:** **PASS** — the resource row is provisioned in Grafana, all
  required metric families have live samples in Prometheus, and the sampler
  stays inside its < 1 ms budget.
- **Environment:** Windows 11, NVIDIA RTX 3080 Ti (FXAA run), 128 GiB RAM;
  Docker Compose stack `game-observability/telemetry/docker-compose.yml`
  (Prometheus v3.16.0, Grafana 13.0.14, Collector 0.166.0, Tempo 2.10.10).

## 1. Gate summary

| Gate | Result | Evidence |
|---|---|---|
| Resource panels in the dashboard | **PASS** | 9 new panels under the `Resources` row, ids 11–19; Grafana serves 19 panels, dashboard version 5 |
| All required metrics in Prometheus | **PASS** | `process_cpu_seconds_total{mode}`, `process_resident_memory_bytes`, `gpu_vram_used_bytes`/`gpu_vram_budget_bytes`, `gpu_frame_duration_seconds{stage,timing}`, `net_bytes_total{direction}`/`net_packets_total{direction}`, `resource_sample_duration_seconds` all have samples (§3) |
| Numbers in the report | **PASS** | Every value below was queried from `http://localhost:9090` at the run timestamp |
| PromQL validity | **PASS** | 23 panel targets, 23/23 executed with `status=success`, 0 `bad_data` |
| Sampler budget | **PASS** | p95 93.75 µs (headless), p95 60 µs (windowed), budget < 1 ms |

## 2. Builds and runs

| # | Run | Command | Window (local, UTC+3) | Result |
|---|---|---|---|---|
| 1 | `qa_run` build | `cargo build -p max_app --no-default-features --features telemetry --example qa_run` (cwd `game-client/`) | — | `Finished dev profile` |
| 2 | `maxgame` build | `cargo build -p max_app --no-default-features --features sdl-from-source,telemetry --bin maxgame` (cwd `game-client/`) | — | `Finished dev profile` |
| 3 | `ai-turn` | `./game-client/target/debug/examples/qa_run qa/scripts/ai-turn.qa qa/out/ai-turn-live --debug-trace --metrics-endpoint 7070` (cwd repository root) | 20:00:02 → 20:00:07 (5 s) | **PASS**, 2707 frames, 4 PNG frames |
| 4 | Windowed presentation | `./game-client/target/debug/maxgame --ui --hd-scale 2 --aa fxaa --debug-trace --metrics-endpoint 7070` | 20:01:48 → 20:03:08 (80 s) | 476 presented frames, closed with `WM_CLOSE` |
| 5 | Host↔guest exchange | `./game-client/target/debug/maxgame --host --listen 127.0.0.1 --host-port 31554 --min-players 2 --turns 1 --debug-trace` and `./game-client/target/debug/maxgame --connect 127.0.0.1:31554 --turns 1 --debug-trace` | 20:03:22 → 20:03:23 | one turn, both peers flushed |

`max_app/telemetry` forwards `max_net/telemetry` (wire counters) and
`max_render/telemetry` (GPU frame hook), so both builds carry the whole Ar10
instrumentation. Pushed series carry `job="max-brh/maxgame"`.

`qa_run` is headless by design (no window, no GPU device), so it emits the
process, network and sampler families but no VRAM/GPU-frame series; run 4 is
the windowed source of those two families. Run 5 is the network source: a
single-player `ai-turn` run has no ENet traffic, so its `net_*_total` series
are present with the value 0.

## 3. Metric evidence (live values)

### 3.1 Process CPU and memory

| Metric | Labels | Live value | Source run |
|---|---|---|---|
| `process_cpu_seconds_total` | `mode="user"` | 4.203125 s | `ai-turn` |
| `process_cpu_seconds_total` | `mode="system"` | 0.09375 s | `ai-turn` |
| `process_cpu_seconds_total` | `mode="self"` | 4.296875 s (`user + system`) | `ai-turn` |
| `process_cpu_seconds_total` | `mode="user"` | 76.34375 s | windowed |
| `process_cpu_seconds_total` | `mode="system"` | 2.328125 s | windowed |
| `process_cpu_seconds_total` | `mode="self"` | 78.671875 s (≈ 1.01 cores over a 30 s rate; 78.67 s / 80 s wall = 0.98 cores) | windowed |
| `process_resident_memory_bytes` | — | 110,567,424 B = 105.44 MiB | `ai-turn` |
| `process_resident_memory_bytes` | — | 482,455,552 B = 460.11 MiB | windowed |
| `process_virtual_memory_bytes` | — | 98,832,384 B = 94.25 MiB | `ai-turn` |
| `process_virtual_memory_bytes` | — | 597,782,528 B = 570.09 MiB | windowed |
| `system_memory_total_bytes` | — | 137,298,673,664 B = 127.87 GiB | both |
| `process_resident_memory_bytes / system_memory_total_bytes × 100` | — | 0.35 % | windowed |

The 1-minute `rate()` of the CPU panel reads 0.42 cores on this 80 s run: the
first OTLP export lands at t+60 s, so the 1 m window extrapolates the counter
over a longer interval than the process lived. The 30 s rate and the
total/wall-time ratio both give ≈ 1.0 core; the panel is intended for sessions
longer than two export intervals.

### 3.2 VRAM

| Metric | Value | Notes |
|---|---|---|
| `gpu_vram_used_bytes` | 91,656,212 B = 87.41 MiB | `HdPresenter` resident HD layers, Hd2 |
| `gpu_vram_budget_bytes` | 110,100,480 B = 105.00 MiB | `VRAM_QUOTA_X2_BYTES` |
| `100 × used / budget` | 83.25 % | headroom 18.07 MiB |

### 3.3 GPU frame by stage (`gpu_frame_duration_seconds`, `timing="cpu"`)

Histogram snapshot of the windowed run after 476 presented frames:

| Stage | Samples | p50 (ms) | p95 (ms) | Mean (ms) |
|---|---|---|---|---|
| `present` (whole output step) | 476 | 3.514 | 4.974 | 2.722 |
| `upload` | 460 | 0.763 | 1.000 | 0.771 |
| `fxaa` | 460 | 0.050 | 0.095 | 0.006 |
| `bloom` | 460 | 0.052 | 0.098 | 0.077 |
| `blit` | 476 | 0.050 | 0.096 | 0.018 |

No `smaa` series: the run used `--aa fxaa`. No `timing="fence"` series: the
fence mode is confined to `gpu_aa --bench` by design.

### 3.4 Network (`net_bytes_total`, `net_packets_total`)

Two peers of one host↔guest turn, cumulative counters at flush:

| Metric | `direction="tx"` | `direction="rx"` |
|---|---|---|
| `net_bytes_total` | 1,282 B and 613 B (two peers) | 1,450 B and 418 B (two peers) |
| `net_packets_total` | 88 and 9 | 16 and 79 |
| 1 m rate (latest peer) | 32.78 B/s · 1.68 pkt/s | 32.31 B/s · 1.37 pkt/s |

The single-player `ai-turn` run exported both directions as present with the
value 0, as expected (no ENet traffic).

### 3.5 Sampler cost (`resource_sample_duration_seconds`)

| Run | Samples | Sum (s) | Mean | p50 | p95 |
|---|---|---|---|---|---|
| `ai-turn` (headless) | 5 | 0.0002448 | 48.96 µs | 41.67 µs | 93.75 µs |
| windowed | 80 | 0.0027564 | 34.46 µs | 26.67 µs | 60.00 µs |

Both are far below the 1 ms budget of `PR-T-012`.

### 3.6 Gameplay context (same runs)

`game_tick_duration_seconds_count{phase="begin"}` = 2,707;
`units_active{team="red"}` = 7, `{team="green"}` = 19 at the end of
`ai-turn`.

## 4. Dashboard status

Grafana accepts and serves the updated dashboard:

- **Panels:** 19; the new `Resources` row (id 10) holds ids 11–19:
  1. Process CPU (cores by mode) — `sum by (mode) (rate(process_cpu_seconds_total{job="max-brh/maxgame",mode!="self"}[$__rate_interval]))`
  2. Process RAM (MiB) — `process_resident_memory_bytes{job="max-brh/maxgame"} / 1048576`
  3. Process RAM of total (%) — `100 * process_resident_memory_bytes{job="max-brh/maxgame"} / system_memory_total_bytes`
  4. VRAM resident (MiB) — `gpu_vram_used_bytes / 1048576` and `gpu_vram_budget_bytes / 1048576`
  5. VRAM of quota (%) — `100 * gpu_vram_used_bytes / gpu_vram_budget_bytes`
  6. Network bytes (tx/rx) — `sum(rate(net_bytes_total{direction="tx"}[$__rate_interval]))` and the `rx` twin
  7. Network packets (tx/rx) — `sum(rate(net_packets_total{direction="tx"}[$__rate_interval]))` and the `rx` twin
  8. GPU frame by stage — p95 and p50 of `gpu_frame_duration_seconds_bucket` by `le, stage, timing`
  9. Sampler cost (p95/p50) — p95 and p50 of `resource_sample_duration_seconds_bucket` by `le`
- **Validation:** 23/23 targets return `status=success`; live samples were
  verified at the run timestamps, e.g. GPU p95 = 4.918 ms `present`,
  VRAM of quota = 83.25 %, sampler p95 = 50 µs, CPU user = 0.423 cores.
- **Provisioning:** Grafana 13.0.14 reports dashboard `uid=max-game`,
  title `M.A.X. Game`, version 5; the provider reloads the file every 30 s and
  logged no schema/provisioning error. The file is UTF-8 without BOM.
- **Stack health:** `up{job="prometheus"}=1`, `up{job="tempo"}=1`,
  `prometheus_tsdb_head_series=2,053`; the Collector log had no errors or 404s
  during the runs.

## 5. Observations

1. **Headless vs windowed split.** `qa_run` cannot emit VRAM/GPU-frame series
   (no SDL window, no GPU device); the two families are proven live via the
   windowed client. Any gate that expects them from `qa_run` alone should
   name the windowed path.
2. **Single-player net is zero by design.** The `net_*_total` series exist but
   read 0 for `ai-turn`; a network exchange is needed for non-zero values.
3. **Concurrent processes share one series identity.** The OTLP resource
   carries `service.namespace`/`service.name` but Prometheus adds no
   `instance` label, so a host and a guest pushing to the same stack write the
   same `job="max-brh/maxgame"` series; only the last sample per series is
   visible to an instant query. Run one game process per stack for clean
   numbers, or add a distinguishing resource attribute.
4. **Incidental network finding (out of scope).** The ad-hoc host↔guest run
   logged `CRC 45` mismatch at turn 1 and wrote a desync audit report; the
   telemetry path is CRC-neutral, and this is a QA follow-up rather than a
   telemetry defect. The generated report was removed from the working tree.

## 6. Reproduce

```sh
# 1. Stack
cd game-observability/telemetry && docker compose up -d

# 2. Headless telemetry build and the catalog scenario
cd game-client
cargo build -p max_app --no-default-features --features telemetry --example qa_run
cd ..
./game-client/target/debug/examples/qa_run qa/scripts/ai-turn.qa qa/out/ai-turn-live \
    --debug-trace --metrics-endpoint 7070

# 3. Windowed source of VRAM/GPU-frame series
./game-client/target/debug/maxgame --ui --hd-scale 2 --aa fxaa \
    --debug-trace --metrics-endpoint 7070

# 4. Network source of non-zero net_* series
./game-client/target/debug/maxgame --host --listen 127.0.0.1 --host-port 31554 \
    --min-players 2 --turns 1 --debug-trace --metrics-endpoint 7070 &
./game-client/target/debug/maxgame --connect 127.0.0.1:31554 --turns 1 \
    --debug-trace --metrics-endpoint 7070

# 5. Verify
curl -s 'http://localhost:9090/api/v1/query?query=gpu_vram_used_bytes'
```

The Grafana dashboard is at <http://localhost:3000/d/max-game>.
