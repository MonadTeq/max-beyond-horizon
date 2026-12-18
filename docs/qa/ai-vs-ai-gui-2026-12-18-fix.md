# AI-vs-AI GUI observation — repeat after the terrain/connection fixes (2026-12-18)

- **Role:** Developer (DeepSeek v4 Flash).
- **Base HEAD:** `e71e476c` — `test(qa): add 100-turn AI-vs-AI GUI observation harness`.
- **Task:** repeat the 100-turn all-AI observation of
  [ai-vs-ai-gui-2026-12-18.md](ai-vs-ai-gui-2026-12-18.md) after the fixes for
  [terrain-placement-root.md](../analysis/terrain-placement-root.md).
- **Harness:** [qa/scripts/ai-vs-ai-gui.qa](../../qa/scripts/ai-vs-ai-gui.qa) through
  `qa_run` (the real in-game frame render, 640×480).
- **Output:** [qa/out/ai-vs-ai-gui-2026-12-18-fix](../../qa/out/ai-vs-ai-gui-2026-12-18-fix/)
  (`log.md`, `summary.txt`, `frames/`, `bases/`).

```sh
game-client/target/debug/examples/qa_run.exe qa/scripts/ai-vs-ai-gui.qa \
    qa/out/ai-vs-ai-gui-2026-12-18-fix --max-frames 500000
```

## 1. Setup change (disclosed)

The RED QA fixture moved from `(36,38)` to `(43,43)`. The old anchor is a coast cell on
The Cooler, and the placement surface gate now refuses a ground building there (the
root cause of Q-AI-GUI-02 §1.2). Both fixture footprints are `Surface::LAND` now; GREEN
keeps `(73,68)`. The rest of the scenario is unchanged: seed 0, Turn Based, The Cooler,
both slots `plugin.bt-tree` with full visibility, no fog of war, turns 1 → 101.

## 2. Verdict

**PASS.** The run reaches turn 101 with `assert screen=InGame`, `game_over=false`,
5 721 rendered frames and 153 images. Both external drivers stay in control for the
whole match:

| Team | Driver | Turns | Accepted | Rejected | Timeouts | Fallbacks | Failures |
|---|---|---|---|---|---|---|---|
| RED | `plugin.bt-tree` | 101 | 550 | 0 | 0 | 0 | 0 |
| GREEN | `plugin.bt-tree` | 100 | 380 | 0 | 0 | 0 | 0 |

There are no `driver fallback` notes in the log. The earlier repeat exposed two
independent order-lifecycle defects beyond the material deadlock: a committed connector
builder cleared off the factory exit ring (the chain never finishes), and a firing unit
re-tasked off its `ORDER_FIRE` (the target stayed pinned and blocked the closing turn).
Both are fixed and pinned by tests; this run is the end-to-end check.

## 3. Connector evidence

The two connector sites that were stuck in the original run now complete:

- GREEN `(75,71)` — `Connector #8331`, completed on turn 5;
- GREEN `(75,68)` — `Connector #8370`, completed on turn 9.

Further GREEN connectors complete at `(75,69)`, `(77,68)`, `(75,68)`, `(75,69)` and
`(79,68)` on turns 14, 17, 20, 23 and 27. The GREEN fixture
`Light Vehicle Plant #8230` at `(73,68)` is a member of the primary complex
(`complex 2`, 14 declared members).

RED builds the connector chain `#61` `(39,41)`, `#114` `(37,41)`, `#179` `(37,40)`,
`#190` `(41,41)`, `#202` `(42,42)`, `#207` `(42,41)` and `#284` `(36,41)` on turns
3–20. Its own fixture-related targets are still detached at the end of this run:
`Light Vehicle Plant #37` (`complex 3`) and `Air Units Plant #283` (`complex 5`) are
singletons, while `Heavy Vehicle Plant #295` sits in `complex 1` (3 members) rather
than the primary `complex 2` (11 members). The connector orders themselves complete;
the remaining factor is which detached target the chain ranks first while construction
plans are forming. This is the residual of regression guard (c) in
[terrain-placement-root.md](../analysis/terrain-placement-root.md) §5, not the
materials deadlock fixed here. It is recorded for the Analyst/Coordinator.

## 4. Other observations

- Production still does not begin in this fixture: `produce=0` for both teams and every
  factory has an empty queue and `paused=false`. The connector sites no longer block
  the factories through missing materials, so this is a separate factory
  power/stock observation for the next QA pass.
- GREEN loses 13 objects, RED loses 5 (see `summary.txt` for the per-object list). The
  match is still running at the duration limit.
