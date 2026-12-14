# bt-tree: difficulty → strategy oracle, in-game tree switching, driver selection

Author: Analyst (DeepSeek v4 Pro). Purpose: one reference for the three
questions the `bt-tree` driver raises against the oracle — (1) how the AI
difficulty (`Opponent`) maps to a strategy, (2) how the strategic layer of the
driver switches strategy mid-match over the tree, and (3) where the slot
driver (`Scripted`/`bt-tree`/`LLM`) is chosen and what to remove so that only
`bt-tree` remains.

Per the analyst rules, every behavior is cited to the read-only Klei Oracle
(`origins/max-cpp-port/`) and to the Rust port (`game-client/crates/…`) with
`file:line`, and every item is stated as **oracle**, **port status**, and
**what to change**.

## Canon

- [strategies-oracle.md](../ai/strategies-oracle.md) — §2 the complete
  `SelectStrategy` mechanics, §4 the `RANDOM` resolution and switch-off.
- [strategic-layer-design.md](../ai/strategic-layer-design.md) — variant A of
  the layer; §3.2–§3.4 the pure functions, §4 the triggers.
- [strategy-triggers.md](../ai/strategy-triggers.md) — the trigger table and
  the owner-decided hysteresis/cadence/cooldown numbers.
- [strategic-layer-gaps.md](../ai/strategic-layer-gaps.md) — the `CG-*` gap
  register, in particular **CG-4** (difficulty absent from `DriverConfig`).
- [ai-port-status.md](ai-port-status.md) — what the builtin AI matches 1:1.
- Oracle (read-only): `origins/max-cpp-port/src/aiplayer.cpp`, `ai.cpp`,
  `enums.hpp`.
- Terminology: [glossary.md](../ai/glossary.md).

---

## 1. Difficulty → strategy

### 1.1 The canon is a score gate + one weighted roll, not a 1:1 table

There is **no** direct "Clueless → X, Apprentice → Y" mapping in the oracle.
The difficulty class gates *which* entries of `strategy_scores[]` become
non-zero, and the final strategy is then drawn by **one weighted RNG roll**
(or forced by the `menu_team_strategy_setting` entry). The two stages of the
canon are:

1. **Primary** — `AiPlayer::SelectStrategy` (`aiplayer.cpp:3719-3955`): the
   difficulty-gated score table, then the weighted roll.
2. **Secondary fallback** — the `RANDOM` → clan resolution in the `need_init`
   block (`aiplayer.cpp:2249-2275`), reached only when the result of stage 1
   is still `AI_STRATEGY_RANDOM`.

Enums (oracle, `enums.hpp`):

- `OpponentType` (`:183-190`): `CLUELESS` 0, `APPRENTICE` 1, `AVERAGE` 2,
  `EXPERT` 3, `MASTER` 4, `GOD` 5.
- `AiStrategyType` (`:306-318`): `RANDOM` 0, `DEFENSIVE` 1, `MISSILES` 2,
  `AIR` 3, `SEA` 4, `SCOUT_HORDE` 5, `TANK_HORDE` 6, `FAST_ATTACK` 7,
  `COMBINED_ARMS` 8, `ESPIONAGE` 9, `AI_STRATEGY_MAX` 10.

Rust equivalents: `max_types/src/enums/teams.rs:90-100` (`Opponent`) and
`:225-242` (`AiStrategy`, `AI_STRATEGY_MAX`).

### 1.2 The difficulty gates (`aiplayer.cpp:3845-3880`)

`count` — the number of viable continents; `close` — the count in close
proximity; `isolated` — the isolated count. Assignments are `=` (not `+=`),
so `Defensive` stays `count` even where two gates both write it.

| Strategy | Score | Difficulty gate (oracle) |
|---|---|---|
| Missiles | `count` | none — always scored (`:3845`) |
| Defensive | `count` | `≥ APPRENTICE` (`:3847-3849`); re-asserted `≥ AVERAGE` when TankHorde not forced (`:3851-3852`) |
| ScoutHorde | `1` if `isolated > 0`, else `count` | `≥ AVERAGE` **and** TankHorde not forced (`:3851-3859`); `×2` on `≥ MASTER` (`:3861-3863`), another `×2` on `≥ GOD` (`:3865-3867`) |
| Air | `2 × close` | none — always scored (`:3870`) |
| Sea | `2 × isolated` | none — always scored (`:3876`) |
| FastAttack | `count − close` | none — always scored (`:3878`) |
| CombinedArms | `2 × (count − close)` | none — always scored (`:3880`) |
| Espionage | `count` | `≥ EXPERT` (`:3872-3874`) |
| TankHorde | force, see below | `≥ AVERAGE` + single viable continent (`:3765-3805`) |

The **TankHorde force** (`:3765-3805`) is the one place a difficulty class
sets a *magnitude*, not just a presence: with `opponent ≥ AVERAGE`, a
`continent_score` that ends at exactly 1 forces `TankHorde` to `1/6/12/24`
for `AVERAGE/EXPERT/MASTER/GOD` (`:3786-3804`). (`Apprentice` and `Clueless`
never reach this branch; see `strategies-oracle.md` §2 item 3 for the
`largest ≤ 80 || this ≥ 80` subtlety.)

The resulting **difficulty → reachable strategies** summary:

| Opponent | Reachable strategies (before the roll) |
|---|---|
| Clueless (0) | Missiles, Air, Sea, FastAttack, CombinedArms (geometry only) |
| Apprentice (1) | + Defensive |
| Average (2) | + Defensive, ScoutHorde, TankHorde force |
| Expert (3) | + Espionage; TankHorde force 6 |
| Master (4) | ScoutHorde ×2; TankHorde force 12 |
| God (5) | ScoutHorde ×4; TankHorde force 24 |

Stage 1 then runs the **forced override** (`:3884-3907`) — the
`menu_team_strategy_setting` value, matched case-insensitively, wins only when
the named strategy has a non-zero score — and the **weighted roll**
(`:3909-3955`): sum the positive scores, zero the strategies already taken by
other computer teams (only when at least one remains), then
`Randomizer_Generate(total) + 1` walks the array in enum order. A zero total
leaves `strategy = AI_STRATEGY_RANDOM` (`:3882`, `:3943`).

### 1.3 The `RANDOM` → clan fallback (`aiplayer.cpp:2249-2275`)

If a team reaches the first turn still `RANDOM` (the score table produced
nothing, or the setting was `random`), the `need_init` block of
`AiPlayer::BeginTurn` resolves it from the team clan:

| Clan | Strategy |
|---|---|
| TheChosen | Air |
| CrimsonPath | Sea |
| AyersHand | Missiles |
| SacredEight | FastAttack |
| SevenKnights | Defensive |
| default (VonGriffin / Musashi / AxisInc / unresolved) | CombinedArms |

The initial value is `strategy = AI_STRATEGY_RANDOM` from `AiPlayer::Init`
(`aiplayer.cpp:2902-2903`); `SelectStrategy` is invoked once per computer team
from `Ai_SetupStrategy` (`ai.cpp:116-120`) during mission setup
(`game_manager.cpp:3098`).

### 1.4 Port status (the builtin AI, `max_core`)

The builtin port is bit-for-bit and keeps both stages:

- `max_core/src/ai/strategy/strategy_choice.rs:54-383` — `select_strategy`,
  the port of `SelectStrategy`. The gates sit at the same relative positions:
  TankHorde force `:63-97` (opponent read `:61`, the `1/6/12/24` match
  `:89-95`), `Missiles :132`, `Defensive :134-136` / `:138-141`,
  `ScoutHorde :143-153` (`Master ×2 :146-148`, `God ×2 :150-152`),
  `Air :155`, `Espionage :157-159`, `Sea :161`, `FastAttack :162`,
  `CombinedArms :163-164`; forced override `:168-184`; weighted roll
  `:186-235`.
- `max_core/src/ai/strategy/strategy_turn.rs:163-171` — the `RANDOM` → clan
  fallback, in `init_tasks` (the `need_init` block).
- `max_core/src/ai/setup.rs:64-80` — `ai_setup_strategy` → `select_strategy`.
- `max_core/src/ai/strategy.rs:288-321` — `AiPlayer::init` resets
  `strategy = Random` and fills the 18 weight tables from `opponent`.

This matches `strategies-oracle.md` §2 and §4 exactly; no change to the
builtin is in scope (N1).

### 1.5 What "canon" means for the `bt-tree` driver

For the driver layer the canonical answer is the same two stages, but the
driver may reproduce stage 1 only as a **pure score of the observation**
(Fair Play, N5/N12), and stage 2 only as the `Random`→clan resolution of a
profile. Concretely:

- The score formulas are transcribed as-is in the driver's
  `score_strategies_with` (see §2.3) — `Missiles/Defensive/Air/Sea/FastAttack/
  CombinedArms/ScoutHorde` use the oracle's `count/close/isolated` arithmetic.
- The **difficulty-dependent** parts (`TankHorde 1/6/12/24`, `Espionage
  Expert+`, `ScoutHorde Master/God ×2`, `Defensive Apprentice+`) are **not**
  reproducible today because the difficulty is not passed to the driver —
  **CG-4** (`strategic-layer-gaps.md` §2). The driver substitutes the
  own-composition proxy documented in §2.3.

---

## 2. In-game tree switching (the strategic layer)

The oracle switches strategy **never** mid-match (`strategies-oracle.md` §4:
`strategy` is a match constant written once and saved/loaded). Any mid-match
switching is therefore a **new driver-layer mechanism** (A3), not an oracle
behavior. It lives in `game-client/crates/max_drivers/src/strategy/` and is
wired into the tree in `max_drivers/src/bt/driver.rs`.

### 2.1 Module map

| Module | Role |
|---|---|
| `strategy/mod.rs` | Layer contract; `StrategyEngine` trait + `ScoringEngine` (`:75-89`); exports |
| `strategy/types.rs` | `Strategy` (10 postures, `:24-45`), `StrategyScores`, `Directive`, `StrategyDecision`, `StrategyTrigger`, `StrategySettings` (with the tuners, `:249-314`); defaults `:317-326` |
| `strategy/rules.rs` | `score_strategies(_with)`, `select_strategy`, `evaluate_strategy(_with)`, `roll_strategy`, `configured_strategy`, `apply_directive(_scored)` |
| `strategy/triggers.rs` | `due`, `evaluation_request`, `tick`, `choose` (hysteresis + cooldown), `s1_divergence`, `switch_line`, `OVERRIDE_LINE` |
| `bt/blackboard/strategy_state.rs` | `StrategyState` on the blackboard: `current` directive, `last` decision, `started_turn`, `last_switch_turn`, `override_turn`, log ring; `commit_strategy` is the only write path (`:101-119`) |
| `bt/driver.rs` | `BtDriver::tick` runs `strategy::tick` before the tree tick and `adopt_directive` rebuilds the tree on a switch (`:578-626`) |
| `bt/profile/strategy.rs` | `StrategyProfile::for_strategy` / `for_clan` / `requested` — the tree data the directive selects |

The trees read the strategy through `blackboard.current_strategy()`
(`strategy_state.rs:50-52`); `BtDriver::adopt_directive`
(`bt/driver.rs:615-626`) maps a changed `Directive.profile` to
`training_tree_for(profile)`, so a switch is a **profile rebuild**, not a new
driver.

### 2.2 What is implemented (triggers + hysteresis + cooldown + cadence)

The layer is **off by default** (`StrategySettings::disabled()`,
`types.rs:330-332`); it turns on only when the slot settings carry
`"strategy":"auto"` or `"strategic":{"enabled":true}` (`types.rs:356-420`).
When on:

- **MatchStart** — the first evaluation writes the *configured* baseline
  without scoring: settings token → clan → `CombinedArms` default
  (`triggers.rs:78-84,152-153`; `rules.rs:212-223`).
- **TurnStart cadence** — every `N` turns (`turn % N == 0`), inside the
  window turns `10…40` (`triggers.rs:100-104,121-130`; `N = 10`,
  `types.rs:317`).
- **Event queue** — a significant journal event does not run the evaluator
  itself; it queues one pass at the nearest `TurnStart` (coalescing),
  and only `TurnStart`-phased ticks evaluate (`triggers.rs:86-98,123-130`).
- **Hysteresis** — the incumbent keeps a flat bonus `X = 2`
  (`min_score_margin`); a challenger must reach `incumbent + X + 1` net
  (`triggers.rs:201-209`).
- **Cooldown** — no second switch inside `min_stable_turns = 10` turns of the
  previous one; the `MatchStart` baseline's first switch is exempt
  (`triggers.rs:211-224`).
- **R3 override (S1 divergence)** — when the incumbent's signature production
  never appeared within one window, and the incumbent is not `Defensive` and
  declares a signature, an evaluation is forced **inside** the cooldown,
  rate-limited to one per window (`triggers.rs:106-119,234-264`).
- **Selection** — deterministic maximum (ties by declaration order) by
  default; `allow_roll` opts into the oracle's weighted roll
  (`rules.rs:124-173`; `triggers.rs:154-156`). `Random` resolves to the
  owner-decided `CombinedArms` (`triggers.rs:348-354`).

A switch writes the canonical HUD line and the `ai_strategy_switches_total`
counter through the same recorder the builtin selection uses
(`rules.rs:407-416`).

### 2.3 The score table and the CG-4 degradation

`score_strategies_with` (`rules.rs:235-272`) transcribes the oracle's
geographic table (`rules.rs:245-253`) and then applies the driver-only
additions:

- **Map-aware rules** (`rules.rs:286-337`; `map-aware-strategy.md` §3.2):
  water share gates/boosts `Sea` (rules 1–2), many small continents boost
  `Air` (rule 4), a single large continent sets `TankHorde` to
  `TANK_SINGLE_LARGE_SCORE` (rule 5), a huge landmass reinforces
  `TankHorde/FastAttack/CombinedArms` (rule 8).
- **Pressure** (`rules.rs:432-560`): the enemy census nudge + the event
  pressure, each capped at `±PRESSURE_CAP` (±4).

**CG-4 degradation** (`rules.rs:41-48`): the oracle gates `TankHorde` on the
difficulty class (`1/6/12/24`) and `Espionage` on `Expert+`. `DriverConfig`
has no `opponent` field (`max_drivers/src/driver.rs:161-184`), so the driver
substitutes the own-composition proxy of the same identity —
`TankHorde = own Tank count`, `Espionage = own Infiltrator count`
(`rules.rs:254-255`) — and rule 5's fixed `TANK_SINGLE_LARGE_SCORE = 4`
(`rules.rs:116`) stands in for the `1/6/12/24` scaling. Until CG-4 closes, the
layer cannot reproduce the difficulty scaling (recorded, not faked).

### 2.4 What remains for "difficulty at start, then tree in game"

The target behavior splits into two phases; the port status of each:

1. **At start — strategy determined by difficulty.** **Not implemented on the
   driver side.** Today the `MatchStart` baseline is `configured_strategy`
   (settings token → clan → `CombinedArms`), never the difficulty. The
   difficulty is known to the host (`LocalSetup.opponent`,
   `max_app/src/local/setup.rs:101`) but is not part of `DriverConfig`
   (`max_drivers/src/driver.rs:161-184`). Closing **CG-4** — adding
   `opponent` to the slot settings JSON the host passes through
   (`strategic-layer-gaps.md` §2, placement **CFG**) — is the prerequisite for
   both the start-time mapping and the mid-game difficulty scaling.
2. **In game — the tree re-evaluates and switches.** **Implemented** (§2.2),
   but gated: the layer is off by default and only the profile-carrying
   training tree runs it (`bt/driver.rs:586-594`); the demo `reference_tree`
   is not strategy-parameterized and ignores the layer.

So the concrete remaining work is: (a) close CG-4 (add `opponent` to the slot
settings), (b) make `configured_strategy` derive the `MatchStart` baseline from
that difficulty instead of (only) the clan/settings, (c) turn the layer on for
the `bt-tree` slot, and (d) replace the CG-4 proxies in `rules.rs` with the
oracle's `1/6/12/24`/`Expert+`/`Master/God ×2` gates once the difficulty is
available. Item (d) is what finally makes the mid-game scores match the
oracle's difficulty scaling.

---

## 3. Removing the driver selection (leave `bt-tree` only)

There are three external drivers, identified by `DriverId`:

| Driver | Id | Where defined |
|---|---|---|
| Scripted demo | `plugin.scripted-demo` (`SCRIPTED_DRIVER_ID`) | `max_drivers/src/scripted.rs:41` |
| bt-tree training | `plugin.bt-tree` (`BT_DRIVER_ID`) | `max_drivers/src/bt/driver.rs:47` |
| LLM | `llm.<model>` (`LLM_DRIVER_PREFIX`) | `max_ai_llm/src/driver.rs:87`; `max_app/src/llm.rs:20` |

The port's own AI (`SlotDriver::Builtin`) is **not** one of these three — it
is the "no driver" state (`LocalSetup::team_drivers[i] == None`,
`max_app/src/local/setup.rs:59`). "Leave only `bt-tree`" therefore means:
drop `Scripted` and `LLM` from every choice point; the `builtin` (no-driver)
state stays as the default.

### 3.1 Inventory — where the driver is chosen

**UI / setup form (`max_app/src/setup/`):**

- `setup/drivers.rs:52-110` — `cycle_team_driver`: the right-click cycle
  `builtin → plugin → bt-tree → llm.<model> → builtin`. This is the core
  choice point.
- `setup/drivers.rs:117-161` — `driver_badge`: labels `plugin`, `bt-tree
  <slug>`, or the model.
- `setup/drivers.rs:166-197` — `driver_status_line`: `--debug-text` status
  (`driver_label` for the non-bt entries).
- `setup/drivers.rs:13-15` — `offer_llm_models`: feeds `llm_models` from the
  `llm` section (called from `ui/pre_game.rs:282-284,526-528,668-670`).
- `setup/drivers.rs:21-23` — `offer_bt_tree_settings`: feeds `bt_tree` (keep).
- `setup/input.rs:53-68` — `right_click` calls `cycle_team_driver` (keep the
  entry point, the cycle shrinks).
- `setup/rows.rs:488-509,532-539` — draws the badge and the status line.
- `setup/clicks.rs:294-296` — clears the driver when a slot leaves
  `Computer` (keep; driver stays a Computer-only attribute).

**Application glue (`max_app/src/`):**

- `drivers.rs:44-57` — `driver_by_id`: builds `ScriptedDriver`, the
  `fair_training_driver`, or `LlmDriver`.
- `drivers.rs:60-62` — `driver_id_known`.
- `drivers.rs:65-74` — `driver_label`.
- `drivers.rs:119-212` — `install_local_drivers_with`: the LLM resolution
  block `:138-170` (resolves `llm.*` against the `SlotProviders` document) and
  the bt-tree settings block `:195-198` (keep the latter).
- `llm.rs` — the whole LLM bridge (`LLM_DRIVER_PREFIX`, `model_options`,
  `is_llm_driver`, `settings_for_driver_id`, `model_label`).

**Settings (`max_app/src/settings*` + `settings.jsonc`):**

- `settings.rs:461` — `Settings.llm: Option<SlotProviders>`.
- `settings.rs:383-386,464` — `DriverSettings` / `Settings.drivers` (keep
  `bt_tree`).
- `settings/file.rs:112,250-267` — parses `drivers.bt_tree.strategy` and the
  `llm` section.
- `settings.jsonc:170-246` — the `llm` section (default provider, per-slot
  overrides, budgets).
- `settings.jsonc:259-263` — `drivers.bt_tree.strategy` (keep).

**Crates / manifests:**

- `max_drivers/src/scripted.rs` — `ScriptedDriver` + `SCRIPTED_DRIVER_ID`
  (the contract reference; can stay in the crate but must not be offered or
  installed).
- `max_drivers/src/manifest.rs:14-21` — `DriverKind::{Builtin, Script, Llm}`.
  Note: `bt-tree` declares `DriverKind::Script` (`bt/driver.rs:458`); "Script"
  is the deterministic-adapter *kind*, distinct from the `plugin.scripted-demo`
  *driver*. Do not remove the `Script` kind.
- `max_ai_llm/` — the whole LLM adapter crate; remove from `max_app`'s
  dependency graph (`max_app/src/drivers.rs:24` imports it) if LLM is dropped
  outright.

### 3.2 What to remove/hide

1. **`cycle_team_driver`** (`setup/drivers.rs:52-110`): reduce to
   `builtin → bt-tree → builtin`. Delete the `SCRIPTED_DRIVER_ID` arm
   (`:65-70`) and the `llm_models` arms (`:71-83`).
2. **`driver_badge` / `driver_status_line`** (`setup/drivers.rs:117-161,
   166-197`): drop the `plugin` and model labels; keep `builtin` and
   `bt-tree <slug>`.
3. **`offer_llm_models` + the `llm_models` field** (`setup/drivers.rs:13-15`):
   remove; `ui/pre_game.rs` stops calling it.
4. **`driver_by_id` / `driver_id_known` / `driver_label`**
   (`drivers.rs:44-74`): keep the `BT_DRIVER_ID` arm only.
5. **`install_local_drivers_with`** (`drivers.rs:119-212`): remove the LLM
   resolution block `:138-170` and the `providers`/`transport` parameters;
   keep the bt-tree `config.with_settings(…)` block `:195-198`.
6. **`max_app/src/llm.rs`** and the **`Settings.llm`** field + the `llm`
   parsing in `settings/file.rs`: remove if LLM is dropped; the `settings.jsonc`
   `llm` section (`:170-246`) is deleted.
7. **`max_ai_llm` dependency** (Cargo.toml + `drivers.rs:24` import): remove
   if LLM is dropped outright.

### 3.3 What to keep

- `plugin.bt-tree` everywhere: `BT_DRIVER_ID` (`bt/driver.rs:47`),
  `fair_training_driver` (`lib.rs:86`), the `bt_tree` settings path
  (`settings.rs:402-444`, `settings/file.rs:250-267`,
  `settings.jsonc:259-263`), and the `BtDriver::configure` strategy resolution
  (`bt/driver.rs:554-576`).
- The `builtin` (no-driver) state and the `SlotDriver::Builtin` /
  `SlotDriver::External` engine seam — the fallback ladder (`ai-plugin-design.md`
  §4.5) still needs it.
- `LocalSetup::team_drivers` / `team_clans` / `set_team_driver` / `drivers()`
  (`local/setup.rs:59,61,218-238`) — still the storage of the `bt-tree` id and
  the team clan (the clan keeps its economy/unit-value role, but it no longer
  selects the driver's strategy).
- `ScriptedDriver` itself may remain in `max_drivers` as the contract reference
  (it is the G2 determinism proof), but it must no longer be offered by the UI
  or built by `driver_by_id`.

**Open decision for the owner** (not assumed here): whether "leave only
`bt-tree`" means (a) a shrunk cycle `builtin → bt-tree → builtin` (the human
still picks the driver per Computer slot), or (b) removing the choice
entirely and forcing every Computer slot to `bt-tree` (drop `cycle_team_driver`
/ the badge and write `Some(BT_DRIVER_ID)` for every Computer slot). This
document enumerates the code for both; the final UX is an owner decision.

---

## 4. Implementation status (2026-12-14)

The owner chose option **(b)** in §3.3, and the difficulty work of §2.4 is
implemented in the same change:

1. **CG-4 closed.** `StrategySettings::opponent` parses the match difficulty
   from the slot settings text, and `StrategySettings::slot_settings(opponent)`
   is the host constructor (`max_drivers/src/strategy/types.rs`). The host
   passes `LocalSetup::opponent` at install (`max_app/src/drivers.rs`).
2. **Difficulty gates are canonical.** `score_strategies_with`
   (`strategy/rules.rs`) applies the oracle's `Defensive ≥ Apprentice`,
   `ScoutHorde ≥ Average` (×2 Master, ×2 God, suppressed by the force),
   `Espionage ≥ Expert` and the TankHorde `1/6/12/24` force. The own-composition
   CG-4 proxies and rule 5 are gone; rule 8 no longer creates TankHorde.
3. **Starting strategy.** `starting_strategy` (renamed from
   `configured_strategy`) is the deterministic maximum of the difficulty-gated
   analysis; `settings.jsonc` and the clan no longer select it. The
   `drivers.bt_tree.strategy` section and `BtTreeSettings` are removed.
4. **Mid-match switching.** The layer is on for every `bt-tree` slot
   (`{"strategy":"auto","opponent":N}`); the existing triggers/hysteresis/
   cooldown and the R3 override run unchanged (`strategy/triggers.rs`).
5. **Driver choice removed.** The `Players` screen has no right-click action,
   no badge and no LLM model list. `GameSetupForm`/`LocalSetup` assign
   `plugin.bt-tree` to every `Computer` slot (`assign_bt_tree_drivers`), and the
   scenario/save-load start paths do the same. `ScriptedDriver` and the LLM
   adapter remain in their crates as contracts; `builtin` remains the engine
   fallback. The QA runner keeps a test-only `builtin_ai SLOT` command for the
   scenarios that pin the fallback's timer/roster; it is not reachable from the
   UI.

