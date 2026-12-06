# Game telemetry stack — Prometheus, Tempo, Grafana

Local observability for **M.A.X.: Beyond Rust Horizon**. The client pushes
OpenTelemetry metrics and traces over OTLP/HTTP; this stack stores the metrics
in Prometheus, the traces in Tempo, and renders both in a provisioned Grafana
dashboard.

The metric and span names are fixed by the catalog:
[`docs/qa/telemetry-catalog.md`](../../docs/qa/telemetry-catalog.md). The
export contract is
[`docs/qa/test-infrastructure-design.md` §11](../../docs/qa/test-infrastructure-design.md#L515),
and the client implementation is
[`max_app::telemetry`](../../game-client/crates/max_app/src/telemetry.rs).

## Topology

```text
maxgame --OTLP/HTTP--> max-game-otlp:7070 --OTLP/HTTP--> max-game-prometheus:9090
        /v1/metrics                    |
        /v1/traces                     +--OTLP/gRPC--> max-game-tempo:4317

Grafana:3000 --Prometheus datasource--> max-game-prometheus:9090
             --Tempo datasource-----> max-game-tempo:3200
```

| Service | Image | Host ports | Role |
|---|---|---|---|
| `max-game-otlp` | `otel/opentelemetry-collector-contrib:0.166.0` | `7070 → 4318` | OTLP/HTTP front door; routes metrics to Prometheus and traces to Tempo |
| `max-game-prometheus` | `prom/prometheus:v3.16.0` | `9090` | Metrics store; OTLP receiver at `/api/v1/otlp/v1/metrics` |
| `max-game-tempo` | `grafana/tempo:2.10.10` | `3200`, `4317`, `4318` | Trace store; query API on `3200` |
| `max-game-grafana` | `grafana/grafana:13.0.14` | `3000` | Dashboards and datasources |

### Why the OTLP collector is the front door

The client takes **one** base endpoint and appends the signal path itself:
`<base>/v1/metrics` and `<base>/v1/traces`
([`TelemetryConfig`](../../game-client/crates/max_app/src/telemetry.rs#L48)).
The two backends do not speak those paths:

- Prometheus serves its OTLP receiver **only** at
  `/api/v1/otlp/v1/metrics`, not at `/v1/metrics`.
- Tempo serves traces at `/v1/traces` and does not ingest OTLP metrics.

Pointing the game at Prometheus on `9090`, or mapping host port `7070` to
Prometheus, therefore still returns `404` for `/v1/metrics` — the mismatch is
in the **path**, not only in the port. `max-game-otlp` is the single component
that accepts both paths on the game's default port and forwards each signal to
its backend. This keeps the game at its default `7070` and Prometheus on its
documented `9090`; no `--metrics-endpoint 9090` override is needed.

## Files

| Path | Purpose |
|---|---|
| `docker-compose.yml` | The four services, ports and named volumes |
| `prometheus.yml` | Self-scrape (`job prometheus`) and Tempo scrape (`job tempo`) |
| `tempo.yml` | Minimal Tempo 2.x config: OTLP receivers, local storage, 24 h retention |
| `otel-collector.yml` | OTLP receiver and the two exporters |
| `grafana/provisioning/datasources/datasources.yml` | Prometheus and Tempo datasources |
| `grafana/provisioning/dashboards/dashboards.yml` | Dashboard provider |
| `grafana/dashboards/max-game.json` | The **M.A.X. Game** dashboard |

## Quick start

Run from this directory:

```sh
docker compose up -d
docker compose ps
```

Wait for Prometheus and the collector to become ready, then open:

- Grafana — <http://localhost:3000> (`admin` / `admin`), dashboard
  **M.A.X. Game** at <http://localhost:3000/d/max-game>.
- Prometheus — <http://localhost:9090>.
- Tempo query API — <http://localhost:3200>.

Stop the stack with `docker compose down`; add `-v` to delete the stored
metrics, traces and Grafana state.

## Connect the game

Build the client with the `telemetry` feature (it is **off** by default; a
build without it reports the missing feature and exports nothing), then run
with `--debug-trace`:

```sh
cd game-client
cargo run -p max_app --features telemetry -- --debug-trace --metrics-endpoint 7070
```

The built executable is `maxgame` (`maxgame.exe` on Windows):

```sh
maxgame.exe --debug-trace --metrics-endpoint 7070
```

The default build also enables `sdl-from-source` and `sound`, so `--features
telemetry` compiles SDL3 and the executable loads `SDL3.dll` at run time. On a
headless machine (CI, server, a container without a video device) build with
the default features off:

```sh
cargo build -p max_app --no-default-features --features telemetry
```

That headless binary exports the same metrics and spans, needs no SDL3 and does
not load `SDL3.dll`; run it with `--debug-trace --metrics-endpoint 7070` as
above.

- `--metrics-endpoint 7070` is the default; the flag is shown explicitly for
  clarity. It sets the **port** only; the host stays `localhost`.
- The base endpoint is `http://localhost:7070`, so the client posts to
  `http://localhost:7070/v1/metrics` and `http://localhost:7070/v1/traces`.
  Both land on `max-game-otlp`, which splits them.
- Point the game at the **collector** (`7070`), never directly at Prometheus
  (`9090`) or Tempo (`4318`): neither backend accepts both signal paths.
- `MAXBRH_OTLP_ENDPOINT` overrides the whole base URL. If it is set, it must
  still point at the collector, for example
  `MAXBRH_OTLP_ENDPOINT=http://localhost:7070`.
- Without `--debug-trace` no exporter is initialized and no socket is opened;
  `MAXBRH_DEBUG_TRACE=1` is the environment equivalent.
- Run logs stay in `logs/maxgame.log` (`MAXBRH_LOG_FILE` overrides the path).

## What the dashboard shows

The dashboard reads the catalog and Ar10 resource metrics directly from Prometheus:

| Panel | PromQL |
|---|---|
| Tick duration by phase | `histogram_quantile(0.95, sum by (le, phase) (rate(game_tick_duration_seconds_bucket[$__rate_interval])))` (plus p50) |
| Units active by team | `sum by (team) (units_active)` |
| Commands processed (rate by type) | `sum by (type) (rate(commands_processed_total[$__rate_interval]))` |
| AI strategy switches (from → to) | `sum by (from, to) (increase(ai_strategy_switches_total[$__rate_interval]))` |
| Process CPU (cores by mode) | `sum by (mode) (rate(process_cpu_seconds_total{job="max-brh/maxgame",mode!="self"}[$__rate_interval]))` |
| Process RAM (MiB) | `process_resident_memory_bytes{job="max-brh/maxgame"} / 1048576` |
| Process RAM of total (%) | `100 * process_resident_memory_bytes{job="max-brh/maxgame"} / system_memory_total_bytes` |
| VRAM resident (MiB) | `gpu_vram_used_bytes / 1048576` and `gpu_vram_budget_bytes / 1048576` |
| VRAM of quota (%) | `100 * gpu_vram_used_bytes / gpu_vram_budget_bytes` |
| Network bytes (tx/rx) | `sum(rate(net_bytes_total{direction="tx"}[$__rate_interval]))` and `sum(rate(net_bytes_total{direction="rx"}[$__rate_interval]))` |
| Network packets (tx/rx) | `sum(rate(net_packets_total{direction="tx"}[$__rate_interval]))` and `sum(rate(net_packets_total{direction="rx"}[$__rate_interval]))` |
| GPU frame by stage | `histogram_quantile(0.95, sum by (le, stage, timing) (rate(gpu_frame_duration_seconds_bucket[$__rate_interval])))` (plus p50) |
| Sampler cost (p95/p50) | `histogram_quantile(0.95, sum by (le) (rate(resource_sample_duration_seconds_bucket[$__rate_interval])))` (plus p50) |
| Service health | `up{job="prometheus"}`, `up{job="tempo"}`, active series, samples appended, uptime |

The labels are the catalog attributes: `phase` (`begin`/`orders`), `team`
(`red`/`green`/`blue`/`gray`/`alien`), `type` (the `PacketKind` discriminant,
plus `state_sync` for packet 54 from the immediate channel), `accepted`, and
`from`/`to` (the `AiStrategy` discriminants). `game_tick_duration_seconds`
uses explicit sub-second buckets (0.0001 s … 1 s), so the p95 separates ticks
instead of collapsing them into a single SDK default bucket. Spans
`game.tick` and `game.process_orders` are stored in Tempo, not converted into
extra metrics.

The resource panels read the Ar10 metric set
([`docs/qa/resource-metrics-design.md`](../../docs/qa/resource-metrics-design.md)
§8): `process_cpu_seconds_total` (`mode`), `process_resident_memory_bytes`,
`process_virtual_memory_bytes`, `system_memory_total_bytes`,
`resource_sample_duration_seconds`, `net_bytes_total`/`net_packets_total`
(`direction`), `gpu_vram_used_bytes`/`gpu_vram_budget_bytes` and
`gpu_frame_duration_seconds` (`stage`, `timing`). Pushed series carry
`job="max-brh/maxgame"` (the OpenTelemetry resource `service.namespace` /
`service.name`) and no `instance` label, so one game process per stack is the
supported layout. The VRAM and GPU-frame series exist only in a run that
presents frames (the interactive client or a `--connect ... --sdl` session);
`qa_run` is headless and emits no VRAM/GPU series, and a single-player run
emits `net_*_total` with zero values because no ENet traffic flows.

## Verify the flow

1. **Targets** — <http://localhost:9090/targets>: the `prometheus` and `tempo`
   jobs must be `UP`. The game has no scrape target by design: it pushes.
2. **Metrics** — <http://localhost:9090/query>; after a short game run, query
   `units_active`, `game_tick_duration_seconds_count` or
   `rate(commands_processed_total[1m])`. The SDK's periodic reader exports
   once every 60 seconds, so allow up to a minute for the first samples. The
   same check from a shell:

   ```sh
   curl -s 'http://localhost:9090/api/v1/query?query=units_active'
   ```

3. **OTLP ingest** — the metric arrives through
   `POST /api/v1/otlp/v1/metrics`, so `prometheus_tsdb_head_series` grows and
   the collector logs the accepted batches:

   ```sh
   docker compose logs --tail=50 max-game-otlp
   ```

4. **Traces** — Grafana → **Explore** → **Tempo** → **Search**, query
   `{ name = "game.tick" }`; the `game.process_orders` span is searched the
   same way. Or use the Tempo API (allow ~10–15 s for the trace to flush):

   ```sh
   curl -sG 'http://localhost:3200/api/search' --data-urlencode 'q={ name = "game.tick" }'
   ```

   Builds made before the client's resource fix carry the SDK's default
   resource, so Tempo shows `service.name = unknown_service` (Prometheus
   likewise labels the pushed series `job="unknown_service"`). After the client
   sets an OpenTelemetry resource in
   [`telemetry.rs`](../../game-client/crates/max_app/src/telemetry.rs), the
   spans and series carry the game's own `service.name`; until then search by
   span name, not by service.

5. **Readiness** — `curl -s http://localhost:3200/ready` returns `ready` and
   `curl -s http://localhost:9090/-/ready` returns `Prometheus Server is Ready.`
   `docker compose ps` reports `healthy` for Prometheus and Grafana (their
   compose healthchecks). Tempo and the collector run distroless images with no
   shell or HTTP client, so they carry no compose healthcheck; probe them from
   the host instead (Tempo `/ready`, the collector via the game's OTLP
   batches).

The four metric names are recorded only when the game runs with the
`telemetry` feature and `--debug-trace`; the dashboard shows panels without
data otherwise.

## Troubleshooting

- **No metrics, traces present** — the collector is receiving but Prometheus
  rejects the push. Check `docker compose logs max-game-otlp` for `404` or a
  connection error, and confirm `--web.enable-otlp-receiver` is in the
  Prometheus command.
- **No data at all** — verify `--debug-trace` and a build with
  `--features telemetry`; a default build prints the missing-feature message.
- **`up{job="tempo"} == 0`** — inspect `docker compose logs max-game-tempo`;
  Tempo also answers on <http://localhost:3200/ready>.
- **Port 7070 already in use** — change the host side of the collector mapping
  (for example `7071:4318`) and pass the matching `--metrics-endpoint 7071`.
- **Stale data or a broken schema after an upgrade** — `docker compose down -v`
  resets the named volumes.

## Versions

Images are pinned for reproducible runs. `grafana/tempo` is pinned to the
**2.10.10** line because the requested minimal configuration is the Tempo 2.x
schema; the floating `grafana/tempo:latest` tag now points at Tempo 3.x, whose
configuration blocks differ. Upgrade the image and `tempo.yml` together.
Prometheus, Grafana and the collector are pinned to their current stable tags.

## References

- [Telemetry catalog](../../docs/qa/telemetry-catalog.md) — the four metrics and
  the two spans with their attributes.
- [Test infrastructure design, §11](../../docs/qa/test-infrastructure-design.md#L515)
  — the OTLP export contract and CRC neutrality.
- [Client exporter](../../game-client/crates/max_app/src/telemetry.rs) and
  [core instrumentation](../../game-client/crates/max_core/src/telemetry.rs).
- [Profiling guide](../../docs/development/profiling.md) — Tracy, the sibling
  observation path.
- [Hard requirements](../../docs/development/hard-requirements.md) — EN, UTF-8
  without BOM, deterministic simulation.
