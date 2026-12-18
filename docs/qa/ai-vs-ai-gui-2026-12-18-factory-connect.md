# AI-vs-AI GUI observation — repeat after the factory connect and production fix (2026-12-18)

- **Role:** Developer (DeepSeek v4 Flash).
- **Base HEAD:** `9895f729` — `docs(qa): record the repeated AI-vs-AI GUI observation`.
- **Task:** repeat the 100-turn all-AI observation after the fixes for
  [factory-connect-production-root.md](../analysis/factory-connect-production-root.md).
- **Harness:** [qa/scripts/ai-vs-ai-gui.qa](../../qa/scripts/ai-vs-ai-gui.qa) through
  `qa_run` (the real in-game frame render, 640×480).
- **Output:** [qa/out/ai-vs-ai-gui-2026-12-18-factory-connect](../../qa/out/ai-vs-ai-gui-2026-12-18-factory-connect/)
  (`log.md`, `summary.txt`, `frames/`, `bases/`).

```sh
game-client/target/debug/examples/qa_run.exe qa/scripts/ai-vs-ai-gui.qa \
    qa/out/ai-vs-ai-gui-2026-12-18-factory-connect --max-frames 500000
```

## 1. Setup

The fixture is unchanged from the previous repeat: seed 0, Turn Based, The Cooler,
both slots `plugin.bt-tree` with full visibility, no fog of war, turns 1 → 101; the RED
QA fixture plant stands at `(43,43)`, GREEN at `(73,68)`. The run reconstructed the
world from scratch.

## 2. Verdict

**PASS.** The run reaches turn 101 with `assert screen=InGame`, `game_over=false`,
7 799 rendered frames and 243 PNG images. Both external drivers stay in control for the
whole match:

| Team | Driver | Turns | Accepted | Rejected | Timeouts | Fallbacks | Failures |
|---|---|---|---|---|---|---|---|
| RED | `plugin.bt-tree` | 101 | 487 | 0 | 0 | 0 | 0 |
| GREEN | `plugin.bt-tree` | 100 | 470 | 0 | 0 | 0 | 0 |

There are no driver fallback notes in the log.

## 3. Connector evidence

The connector chain now runs through the whole match instead of stalling after the base
ring: RED places connectors from turn 3 through turn 62 (36 built structures in total),
GREEN from turn 2 through turn 99 (52 built structures in total). The chain uses
orthogonal only (merge) cells and prioritises the factories, so every own factory ends in
the primary complex:

- RED: `complex 1`, 39 declared members — `Light Vehicle Plant #37` @(43,43),
  `Heavy Vehicle Plant #346` @(46,43), `Air Units Plant #483` @(37,45).
- GREEN: `complex 1`, 55 declared members — `Light Vehicle Plant #8230` @(73,68),
  `Heavy Vehicle Plant #8540` @(72,63), `Air Units Plant #8682` @(69,66).

The previously stranded factories (`#37`, `#316`, `#387` in the earlier repeat) are all
members of the base complex at the end of this run.

## 4. Production evidence

The production floor is reached on both sides (`produce=3` each — the `ORDER_BUILD`
orders the root analysis calls `produce`), and every factory queue is non-empty in the
primary complex:

| Team | Factory | Queued | Turn |
|---|---|---|---|
| RED | Light Vehicle Plant #37 | `Scout` | 21 |
| RED | Heavy Vehicle Plant #346 | `Tank` | 40 |
| RED | Air Units Plant #483 | `Fighter` | 72 |
| GREEN | Light Vehicle Plant #8230 | `Scout` | 8 |
| GREEN | Heavy Vehicle Plant #8540 | `Tank` | 40 |
| GREEN | Air Units Plant #8682 | `Fighter` | 78 |

The complexes hold `raw=62`, `fuel=52` (RED) and `raw=62`, `fuel=194` (GREEN), with the
Power Generator in the same complex. The queues are `paused=true` under the power
optimizer (`complex power=0`): each base still runs a single Power Generator, which does
not cover the mine, the refinery and three factories at once. No unit finished inside the
100-turn window (`produced=0`). The `ORDER_BUILD` invariant of root analysis §5.2 is met;
the remaining power supply is an independent observation for the next iteration.

## 5. Other observations

- Both drivers accepted every order they produced; no driver rejects, timeouts,
  fallbacks or failures.
- The match is still running at the duration limit.
