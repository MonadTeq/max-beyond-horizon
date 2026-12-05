# The full automatic engine-coverage plan (max_core)

> **Status: DONE (phases 1–5).** The manual-run gate is reached —
> see the phase outcomes below and `docs/PLAN.md` §7. The bugs found along the way
> are fixed (combat XP, isqrt, the alloc conversion, the GainExperience guard, the UnitId
> collision, the MapHash x_shift, the MapHash add_ex mode). One open data
> question remains: `ATTRIB_TURNS` in SAVE2.CAM vs `SC_ATTRI+SC_CLANS` (Klei) — see §7.

The goal: before any manual/windowed testing, close the **engine** (`max_core`)
with automatic tests so that every mechanic is proven by three layers:
a unit test, an integration scenario, determinism (CRC/replay/snapshot).

The entry gate to the manual run (1.2/1.3): **the coverage matrix below — every
"target proof" cell green**.

## 1. The proof principles

For every mechanic — three levels, all mandatory:

| Level | What it proves | Tool |
|---|---|---|
| **U — unit** | a pure function/structure: boundaries (0, MAX, error), invariants | `#[cfg(test)]` in `src/*.rs` |
| **I — integration** | a `GameState` scenario: "given → orders → ticks → the expected state" | `max_core/tests/*.rs` |
| **D — determinism** | bit-for-bit with an oracle/a benchmark | CRC16, `replay_digest_bytes`, `state_checksum`, the V70 byte-for-byte |

The oracle (AGENTS.md rule 3): Interplay → Klei → the human. The expected values —
from `origins/max-cpp-port` (structure/names) and `origins/max-original`+`origins/max-original-dasm`
(the truth); anything disputable — an escalation.

## 2. The engine coverage matrix

Legend: ✅ covered, 🟡 partial (needs closing), ❌ none/thin.

### 2.1 The core (27 modules)

| Module | Mechanic | U | I | D | The target proof (what to close) |
|---|---|---|---|---|---|
| `crc.rs` | CRC16, digest | ✅ | ✅ p7 | ✅ | — |
| `rng.rs` | the generator | ✅ | 🟡 | ✅ | seeding/boundaries |
| `hash.rs` | the hash constants | ✅ | 🟡 | 🟡 | collisions/parity |
| `frames.rs` | animation, timings | 🟡 | ❌ | 🟡 | the frame cycle, wrap, pauses |
| `classification.rs` | the enum classification | ✅ | 🟡 | 🟡 | the parity of all variants |
| `access.rs` | the surface/passability | 🟡 | ✅ fog | 🟡 | water/fords/blocking |
| `pathfinding.rs` | path/cost | 🟡 | ❌ | 🟡 | A*/detour, impassability, the target unreachability |
| `unit_values.rs` | attributes, upgrades | ✅ | 🟡 | 🟡 | the parity of all tables |
| `unit.rs` | the unit state | 🟡 | ❌ | 🟡 | the order transitions, fuel/ammo |
| `unit_order.rs` | orders | ✅ | 🟡 | 🟡 | every order → the effect |
| `order.rs` | the DSL orders | ✅ | 🟡 | 🟡 | parsing/validity |
| `team.rs` | the team, clans | ✅ | 🟡 | 🟡 | all clans/upgrades |
| `complex.rs` | complexes/connectors | 🟡 | ✅ econ | 🟡 | the full graph: mines↔factories, power |
| `alloc.rs` | the mining allocation | ✅ | 🟡 | 🟡 | limits/shares |
| `production.rs` | production | 🟡 | ✅ prod | ✅ | all units/factories, the cost |
| `power.rs` | power | 🟡 | ✅ econ | 🟡 | surplus/deficit/shutdown |
| `combat.rs` | combat, damage, XP | 🟡 | ✅ combat | 🟡 | all weapon types, fog, return fire |
| `research.rs` | research | 🟡 | ✅ research | 🟡 | all topics, the cost, the allocation |
| `deploy.rs` | landing/deployment | 🟡 | ❌ | 🟡 | the landing points, the forbidden zones |
| `transfer.rs` | cargo transfer | 🟡 | ✅ transfer | 🟡 | all resources/limits |
| `victory.rs` | the victory conditions | 🟡 | ❌ | 🟡 | Duration/Score, elimination |
| `events.rs` | the event dispatcher | 🟡 | ❌ | 🟡 | delivery/order |
| `save.rs` | V70 reading | 🟡 | ✅ v70 | ✅ | all fields, corrupt files |
| `save_write.rs` | V70 writing | 🟡 | ✅ save_write | ✅ | byte-for-byte, derelict |
| `game.rs` | the game state machine | 🟡 | ❌ | 🟡 | phases, turn transitions, the network |
| `setup.rs` | the game setup | 🟡 | ❌ | 🟡 | planet/players/clans/victory |
| `lib.rs` | re-exports | ✅ | — | — | — |

### 2.2 The AI (port A, 18 files)

| Area | Modules | U | I | The target proof |
|---|---|---|---|---|
| Strategy/choice | `strategy.rs`, `weight.rs` | 🟡 | ✅ ai_p6 | continents, the strategy force, the seed path |
| Weight tables | `weight_tables.rs` | ✅ | 🟡 | 192 entries + rebuild |
| Build orders | `build_orders.rs` | ✅ | 🟡 | 10 order strategies |
| Production | `tasks/build.rs`, `tasks/create.rs` | 🟡 | ✅ ai_p6 | PlanNextBuildJob, all factories |
| Combat | `attack.rs`, `tasks/combat.rs` | 🟡 | 🟡 | EvaluateAssault, census, the reserve |
| Research | `research.rs` | ✅ | ✅ ai_a5 | topics/upgrades |
| Recon/fleet | `tasks/search.rs`, `tasks/move_tasks.rs` | 🟡 | ✅ ai_a6 | TaskExplore, the crossing |
| Misc | `task.rs`, `task_manager.rs`, `threat.rs`, `reminders.rs`, `tasks/misc.rs`, `tasks/mod.rs`, `mod.rs` | 🟡 | 🟡 | the task lifecycle, priorities |

## 3. The phases (by risk → rarity)

**Phase 1 — the core-critical (the state machine + the economy).** `game.rs`, `setup.rs`,
`deploy.rs`, `victory.rs`, `events.rs` — thin now, and this is the game's skeleton.
The goal: "creation → phases → ticks → victory/defeat" integration scenarios.

**Phase 2 — units/combat.** `unit.rs`, `combat.rs`, `unit_order.rs`, `order.rs`,
`pathfinding.rs`, `frames.rs` — all order transitions, all weapon types, obstacle
detour, the animation cycle.

**Phase 3 — the economy/resources.** `complex.rs`, `alloc.rs`, `power.rs`,
`transfer.rs`, `production.rs`, `research.rs` — the full complex graph,
the mining shares, surplus/deficit, all costs.

**Phase 4 — saving/determinism.** `save.rs`, `save_write.rs`, `crc.rs`,
`rng.rs`, `hash.rs`, `access.rs`, `classification.rs`, `unit_values.rs`,
`team.rs` — the V70 byte-for-byte (all fields, corrupt files), the CRC/snapshot against the benchmark.

**Phase 5 — the AI integration.** Every AI area — a "put: a base +
an enemy → N turns → the expected tasks/units/CRC" scenario. To fix port A.

## 4. The tools and regression

- All tests — `cargo test -p max_core --no-default-features` (native MSVC).
- Determinism: `p7` (`mini_replay_matches_cpp_digest_bit_for_bit`,
  `network_crc_matches_cpp_vector_bytes`) — a regression barrier, do NOT touch.
- For phases 1–5 — new integration files `max_core/tests/<mech>.rs`; the units —
  in `src/<module>.rs`.
- The AI CRC is pinned in `analysis/ai-port-status.md`; on an AI change —
  update the table there.

## 5. The readiness metric (the manual-run gate)

- The §2 matrix: no ❌; all the "🟡 target" ones closed U+I+D.
- `cargo test -p max_core --no-default-features -q` — green.
- `p7` and the golden digest — no regressions.
- Every closed module has at least: 1 unit per invariant, 1 integration per
  scenario, 1 CRC/snapshot per determinism.

## 6. The execution order and roles

1. **QA (v4 Flash)** — accept the plan, maintain the coverage matrix, write scenarios.
2. **Developer (v4 Flash)** — the unit/integration tests per phase (with the oracle).
3. **Analyst (v4 Pro)** — the expected values from Interplay/Klei on disputes.
4. **Coordinator** — accepting each phase, updating the matrix, escalation.
