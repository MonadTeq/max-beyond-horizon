# Strategic layer risks: wrong choices, fallback interplay, layer granularity (A5)

Author: Analyst (DeepSeek v4 Pro). Purpose: the risk catalog of the strategic
layer (a wrong strategy choice — how it is measured and logged), the
interaction of the layer with `BuiltinForTurn`/`BuiltinForMatch` and
`SlotDriver::External`, and the analysis whether different `AiStrategy` values
need different layers. Decision points for the owner are collected in §5.

## Canon

- [ai-plugin-design.md](../architecture/ai-plugin-design.md) — N1–N12 (163–176);
  §3.4 the command contract (264); §4.5 the fallback ladder (468–486); §4.6
  the event stream (488); §4.6.4 the resync discipline (552–579); §4.6.7 the
  watchdog and budgets (605–612); §9.5 the builtin-migration fork (1441–1580,
  the recommendation at 1543).
- [strategies-oracle.md](strategies-oracle.md) — the fixed-strategy fact (A1
  §4) that makes mid-match switching a layer invention, and the cheating list
  (A1 §5) the layer must not inherit.
- [strategic-layer-gaps.md](strategic-layer-gaps.md) — CG-1…CG-9 (which inputs
  exist) and the directive map (A4).
- [strategy-triggers.md](strategy-triggers.md) — the hysteresis (X = +2, Y = 3,
  cooldown 10) whose violations are the risks cataloged here.
- [scripted-ai-training.md](../development/scripted-ai-training.md) §4.3 the
  metrics M1–M5 (665–691), §4.3 the CRC warning (689–691).
- Host facts: `DriverHost`/`DriverSlotState` — `max_drivers/src/host.rs:154-214,
  264-279`; `FallbackPolicy` — `max_drivers/src/driver.rs:228-242`;
  `DriverReport` — `driver.rs:251-293`; the slot map outside the snapshot —
  `scripted-ai-training.md:691` (`driver_slot.rs:73-88`).
- Terminology: [glossary.md](glossary.md) (`strategy_age_ticks`, `S1
  divergence`, the hysteresis).

## 1. Risk catalog

| Id | Risk | Detection metric | Log/record |
|---|---|---|---|
| R1 | **Oscillation** — the evaluator flips between two strategies every window (the hysteresis is too weak or the fit scores are noise-dominated) | switch count per match > 1 (a 50-turn match has ≤ 3 windows after turn 10); the S-signals below do not improve after the second switch | every switch is a line in the strategic log: `turn, from → to, scores[], pressures[]` — the same "noticeable event" discipline as the §4.5 fallback notice (`ai-plugin-design.md:485-486`) |
| R2 | **Fog-blind switch** — a switch based on a census the fog skewed (a big enemy force left the scan; the evaluator reads it as "no threat") | the CG-2 aggregate shows the census shrank by `EnemyLost` right before the switch; M3 exchange worsens within one window after it | the log line carries the census inputs (`seen` counts per type) so a post-match review can prove the cause |
| R3 | **Wrong-choice lock-in** — the incumbent bonus X keeps a failing strategy for the whole match (the symmetric risk of R1) | S1 divergence: the strategy's signature production (A1 §3.3/§3.4/§3.6 types from `profile.weights`/`plants`) never appears within N turns — a horde without Scouts, an Air profile without a Fighter cohort | S1 is computed from own `Production` events + `own_units` types (`observer.rs:174-271`); **owner rule (2026-12-06):** an S1 divergence forces an evaluation even inside the cooldown, only when the incumbent is not `Defensive`; the override resets the cooldown and is logged `Strategy override: S1 divergence, forcing re-evaluation` ([strategy-triggers.md](strategy-triggers.md) §2) |
| R4 | **Switch cost waste** — a mid-match plant switch strands the current plant line (a Sea slot that switches away from a built SHIPYARD) | M1 economic pace drops in the window after the switch (the new plant chain restarts from scratch) | the log carries `plants` before/after; the evaluator must discount a challenger whose plant line does not exist yet (a switch to Sea with no shipyard costs +1 threshold) |
| R5 | **State migration bug** — the profile rebuild loses or misreads the blackboard memory (`seen`, `construction_sites`, the census) | unit tests: switch with a non-empty `construction_sites`/`seen` must keep both maps identical (`blackboard.rs:210-268`); integration: a switch mid-match produces a valid replay (determinism, N2) | the tree's `configure` path is the only mutation point (`bt/driver.rs:517-535`) — a single place to pin with a test |
| R6 | **Budget/priority inversion** — the evaluator pass consumes the operation budget (§4.6.7, `BT_MAX_OPERATIONS = 512`) and starves the tree's own tick | the evaluator is capped at its own sub-budget (proposal: 32 operations, one pass per `TurnStart`) and runs before the tree tick; `budget_exhausted` is already surfaced (`blackboard.rs:493-496`) | log the evaluator's operation count per pass; a pass that exhausts its sub-budget is skipped, not retried (the turn must go on) |
| R7 | **Determinism break** — a trigger decision that reads a clock, an event order, or the game RNG | the N2/N9 gates: the evaluator reads only `turn_counter`/`seq` and its own `DriverRng`; the two-runs-one-seed replay check of §4.3 (d) covers it | the strategic log is a pure function of the view/events, so it replays identically |
| R8 | **Fair Play leak** — a trigger that consumes CG-3/CG-4/CG-6 inputs (enemy economy/research, enemy start positions) | the grep gate of F2 (`ai-plugin-design.md:1146-1150` style: no `GameState`/`AiState` access from the driver crate) + the N12 derivability test per new input | any new evaluator input goes through `AiVisibleEvent::derivable_from` (`event_model.rs:294-462`) |

The outcome metrics behind R1–R4 are the existing M1–M5
(`scripted-ai-training.md:672-678`) plus the layer's own S1 (above): a switch
is judged **good** when M3 exchange and M5 trajectory improve within one
window, **bad** when M1/M2 drop without M3/M5 recovering.

## 2. Interaction with `BuiltinForTurn` and `SlotDriver::External`

Facts first:

- The fallback ladder is per slot (`FallbackPolicy`, `driver.rs:228-242`); the
  default is `BuiltinForTurn` (owner decision 2026-12-01).
- `BuiltinForTurn` hands **exactly one turn** to the port's own AI
  (`ai_begin_turn`, the `need_init` path that recreates the tasks from
  scratch — `ai-plugin-design.md:473-476`); during that turn the slot's driver
  state is `Suspended` and `DriverHost::has_driver` reports `false`
  (`host.rs:200-214`), the driver takes the slot back on the next
  `begin_turn`.
- `BuiltinForMatch` retires the driver (`DriverSlotState::Retired`,
  `host.rs:278-279`) and the caller keeps `SlotDriver::Builtin` for the slot
  (`host.rs:158-159`); the slot map itself is outside the snapshot, so the
  builtin's own CRC pins are untouched by a switch (`scripted-ai-training.md:689-691`).

Consequences for the strategic layer:

1. **The builtin turn plays its own strategy, not the driver's.** The builtin
   `AiPlayer` uses the setup strategy (`Ai_SetupStrategy` → `SelectStrategy`,
   `strategies-oracle.md` §2) regardless of what the driver chose at runtime.
   One turn of the other strategy is a mild perturbation (the builtin spends
   gold and may start a plant the driver's profile does not want) — the layer
   must **not** fight it: on the next `TurnStart` the evaluator re-reads the
   fresh view (the resync discipline, §4.6.4) and the tree's per-turn `issued`
   memory is cleared by the turn change anyway (`blackboard.rs:369-371`).
2. **Treat a fallback turn as a forced resync.** The driver's journal may have
   missed events while suspended; the evaluator must re-derive its counters
   from `ViewHistory`/the fresh snapshot instead of trusting the journal
   window (`observer/events.rs:200-215`). The blackboard already has the
   `resynced` flag for exactly this (`blackboard.rs:216-218`).
3. **`BuiltinForMatch` discards the layer state.** The driver is retired with
   its blackboard; a later re-install (`DriverHost::install`, `host.rs:160-196`)
   starts from a fresh `configure` — the strategic layer must not persist
   anything outside the driver (N2: driver state is not part of the snapshot;
   there is no other store for it).
4. **No concurrent double-brain.** The builtin and the driver never command
   the same turn: `has_driver` gates the caller's path (`host.rs:198-214`), so
   the layer's only obligation is the post-handoff reconciliation of item 1.
5. **`SlotDriver::External` and the layer's switches.** A mid-match strategy
   switch of the driver is internal to the driver (a tree rebuild, §3.4
   commands only) — the slot map does not change, so the host, the replay
   header and the UI badge stay `External`. The switch appears in the replay
   only through the commands it produces (N2), which is the desired property.

## 3. One layer or a layer per `AiStrategy`?

**Recommendation: one generic evaluator parameterized by profiles, with a
three-row policy table — not ten layers.**

- The oracle itself has **one** mechanism for all ten strategies (one score
  table, one weighted roll — `strategies-oracle.md` §2); the differences are
  data (weights, orders, plants), which is exactly how the training tree
  already consumes strategies (§4.6.8 "strategies as data",
  `profile/strategy.rs:48-315`).
- The ten strategies fall into three behavior clusters, and only the cluster
  changes the switch policy, not the machinery:

  | Cluster | Strategies | Policy row |
  |---|---|---|
  | Hold (geography-pinned) | Defensive, Air, Sea | the static geography half of the fit score dominates; switches are rare and mostly event-forced (A3 §3 rows) |
  | Flood (tempo) | ScoutHorde, TankHorde, FastAttack | the pressure inputs dominate; the cooldown and the horde premium are enforced (A3 §3) |
  | Mix (range/stealth) | Missiles, CombinedArms, Espionage | the range/stealth events dominate; CombinedArms is the anchor (the owner-decided default, `profile/strategy.rs:7-12`) |

- Ten layers would multiply the test surface by ten with no new behavior and
  would invite per-strategy drift from the oracle data; one layer with three
  data rows keeps the A3 table as the single source of the differences.
- Scope note: the layer exists **only** for the training tree
  (`training_tree_for`); the demo `reference_tree` is not strategy-parameterized
  (`bt/driver.rs:56-84`) and stays out of scope — a different layer per
  `AiStrategy` would be dead code there.

## 4. Logging and observability

- The strategic log: one bounded line per evaluation and one per switch —
  `turn, incumbent, scores[10], pressures[], decision, sub-budget used` —
  carried by the driver's own accounting, mirroring the `DriverReport` shape
  (`driver.rs:251-293`; a strategic field is additive, like `reasoning` was,
  `:273-286`). It never enters the snapshot (N2) and is written by the
  smoke/headless run the same way `last_prompt` is (`:289-290`).
- **The HUD line (owner decision 2026-12-06):** every switch is visible in
  the HUD log with the canonical format
  `Strategy changed: <from> -> <to> (score <challenger> vs <incumbent>, age <t>)`
  — the oracle names, e.g.
  `Strategy changed: Defensive -> TankHorde (score 4.1 vs 3.8, age 12)` —
  where `age` is `strategy_age_ticks` ([glossary.md](glossary.md)). The S1
  override is logged as
  `Strategy override: S1 divergence, forcing re-evaluation`. This is
  diagnostics (A5, the M-metrics), not UI decoration: the player and QA must
  see the switch (the §4.5 fallback-notice precedent,
  `ai-plugin-design.md:485-486`).
- The QA gate: the A3 thresholds (X, Y, cooldown, the override of R3) are
  pinned by unit tests in `max_drivers/src/bt/*_tests.rs` (the blackboard/
  profile test style) and by one integration scenario in `tests/` per
  `test-organization.md`; the two-runs-one-seed replay check covers R7.

## 5. Owner decisions (2026-12-06) — the record

The layer model is **decided** (owner): variant A — one pure Rust layer, Lua
later, both triggers, a new module ([strategic-layer-design.md](strategic-layer-design.md)
§0, D1/D4/D8). The decisions on this study's open points, as confirmed:

1. **Cadence N** — **N = 10, window turns 10…40 of 50; the baseline before
   the harness measurement is MatchStart-only** (the oracle-faithful start);
   recorded in [strategy-triggers.md](strategy-triggers.md) §3.
2. **Hysteresis** — **X = +2 / Y = 3 / cooldown 10 confirmed as defaults**;
   if the harness (R1–R8, M1–M5) shows the hysteresis too «sticky», X/Y are
   the first values to reduce; recorded in [strategy-triggers.md](strategy-triggers.md) §2.
3. **Switch visibility** — **a HUD-log line per switch**, the canonical
   format of §4; silent switching is rejected.
4. **R3 override** — **allowed, with the narrow rule**: only on S1 divergence
   and only when the incumbent is not `Defensive` (the «turtle» profile); the
   override resets the cooldown and is logged (the `Strategy override` line);
   recorded in [strategy-triggers.md](strategy-triggers.md) §2 and [glossary.md](glossary.md).
5. **CG priority** — **CG-2 first** (the census aggregate, the hard
   dependency), then CG-1/CG-4/CG-7; CG-3/CG-6 stay closed by policy (N5/N12);
   recorded in [strategic-layer-gaps.md](strategic-layer-gaps.md) §4.
6. **Cross-check fix** — the design draft's stale «first A2 instance» (the
   packet 10 table) is corrected: the table already exists
   (`ViewEconomy.base_values`/`current_values`, `observer.rs:376-385`, cycle
   5) — fixed in [strategic-layer-design.md](strategic-layer-design.md) §5.
7. **Evaluator sub-budget** — 32 operations per `TurnStart` pass (R6), to be
   tuned by measurement per HR-5.3 before any performance claim (not
   separately contested).
