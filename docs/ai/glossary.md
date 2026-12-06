# Strategic layer glossary (docs/ai)

Owner: Analyst (DeepSeek v4 Pro). Purpose: the canonical names of the
strategic layer of the driver AI, so that agents use `Strategy`, `Directive`
and the trigger terms in exactly one sense (owner decision 2026-12-06 — the
layer terms go into the glossary, with links to the canonical sources). The
project-wide glossary stays in [glossary.md](../glossary.md); the AI-layer
terms live here.

## Terms

| Term | Definition | Canonical source |
|---|---|---|
| **Strategic layer** | The evaluator that scores the strategies against the observation, picks one and hands the parameters to the trees: `score_strategies` → `select_strategy`/`roll_strategy` → `apply_directive`. One layer for all ten strategies (owner decision, variant A), enabled per slot, off by default. | [strategic-layer-design.md](strategic-layer-design.md) §0, §2, §3 |
| **`Strategy`** | The layer-owned enum of the ten oracle postures (`Random`, `Defensive`, `Missiles`, `Air`, `Sea`, `ScoutHorde`, `TankHorde`, `FastAttack`, `CombinedArms`, `Espionage`); the layer's vocabulary is the oracle's (`AiStrategyType`, `enums.hpp:306-318`) with lossless conversion to/from `max_core`'s `AiStrategy`. | [strategies-oracle.md](strategies-oracle.md) §1; [strategic-layer-design.md](strategic-layer-design.md) §3.1 |
| **`Directive`** | The compiled decision the trees consume: `{ strategy, profile }` — the chosen posture plus its `StrategyProfile` (weights, plants, upgrades, aggression, defense). Computed once per evaluation by `apply_directive`. | [strategic-layer-design.md](strategic-layer-design.md) §3.1 |
| **`current_strategy`** | The blackboard field the trees read: `Option<Directive>`; `None` before the first evaluation or with the layer disabled (the trees keep their existing `StrategyProfile::default()` fallback — CombinedArms). Only `apply_directive` writes it. | [strategic-layer-design.md](strategic-layer-design.md) §3.3 |
| **`strategy_age_ticks`** | How long the incumbent strategy has held — the turn counter the hysteresis reads for the `min_stable_turns` (cooldown) rule; reported in the switch log line as `age <t>`. | [strategy-triggers.md](strategy-triggers.md) §2; [strategic-layer-risks.md](strategic-layer-risks.md) §4 |
| **`enemy_pressure`** | The signed per-window bias the evaluator adds to the challenger scores from the combat events (`UnitAttacked`, `UnitDestroyed`, `AttackAggregate`, the S1 divergence signal): +2 per confirmatory event class, capped at ±4. A pure function of the observation (N12). | [strategy-triggers.md](strategy-triggers.md) §3; [strategic-layer-gaps.md](strategic-layer-gaps.md) §2 (CG-2) |
| **`StrategyScores`** | `[u16; 10]` — the oracle's `strategy_scores[AI_STRATEGY_MAX]` (`aiplayer.cpp:3725`) as driver data. | [strategic-layer-design.md](strategic-layer-design.md) §3.1 |
| **`StrategyDecision`** | The diagnostics record of the last evaluation: scores, chosen strategy, trigger, turn, `seq`. The determinism anchor. | [strategic-layer-design.md](strategic-layer-design.md) §3.1 |
| **`StrategyTrigger`** | Why the evaluation ran: `MatchStart`, `TurnStart { n }` (every N = 10 turns, window turns 10…40 of 50), or `Event { kind }` (the §4.3 significance subset). | [strategy-triggers.md](strategy-triggers.md) §2–3 |
| **Hysteresis** | The anti-flap rule, owner-confirmed defaults: the incumbent gets **X = +2** on the 0…10 score scale; a switch needs a net lead of **Y = 3**; the **cooldown is 10 turns** (`min_stable_turns`). If the harness (R1–R8, M1–M5) shows the hysteresis too «sticky», X/Y are the first values to reduce (owner note). | [strategy-triggers.md](strategy-triggers.md) §2; [strategic-layer-risks.md](strategic-layer-risks.md) §1 (R1) |
| **S1 divergence** | The wrong-choice signal: the incumbent strategy's signature production (its `profile.weights`/`plants` types, A1 §3.3–3.6) never appeared within N turns. An S1 divergence forces a re-evaluation **inside** the cooldown (owner rule: only when the incumbent is not `Defensive` — the «turtle» profile; the override resets the cooldown and is logged as `Strategy override: S1 divergence, forcing re-evaluation`). | [strategic-layer-risks.md](strategic-layer-risks.md) §1 (R3); [strategy-triggers.md](strategy-triggers.md) §2 |
| **`CG-*`** | The A2 gap register ids (`CG-1`…`CG-9`) — observation inputs the evaluator wants but the current `PlayerView(FogOfWar)`/events do not carry; implementation order (owner): CG-2 first, then CG-1/CG-4/CG-7; CG-3/CG-6 stay closed by policy (N5/N12). | [strategic-layer-gaps.md](strategic-layer-gaps.md) §2 |

## Notation rules

- The layer speaks the **oracle names** (`Defensive`, `TankHorde`, …), never
  nicknames: in logs the owner's `Expand → Turtle` example is written
  `Strategy changed: Defensive -> TankHorde (score 4.1 vs 3.8, age 12)`
  (owner decision 2026-12-06).
- `age` in the log line is `strategy_age_ticks`; `score a vs b` are the
  challenger's and the incumbent's post-hysteresis scores.
- Everything the layer reads at a `seq` is derivable from
  `PlayerView(FogOfWar)(seq)` ∪ the `AiVisibleEvent` journal (N12) — the
  terms above name data, never `GameState` access.
