# Map-aware strategy selection — oracle facts, the port gap, and the proposal (A5)

Author: Analyst (DeepSeek v4 Pro). Purpose: answer three questions for the
owner's task «let the AI pick a strategy depending on the planet map»:

1. **Oracle** — which map factors `SelectStrategy` already considers, with
   file:line references.
2. **Port** — which of those factors are live in the driver's strategic layer
   (`max_drivers/src/strategy/`), which are absent.
3. **Proposal** — explicit map signals (`water_ratio`,
   `land_continents_count`, `avg_continent_size`) → strategy weights, as a
   signal→strategy→rule table, with the concrete changes for the Developer.

Scope: the **driver** strategic layer only. Nothing here touches the builtin
port `max_core/src/ai/strategy/strategy_choice.rs` (N1 — the oracle's
bit-for-bit copy stays as is).

## Canon

- Oracle (read-only): `origins/max-cpp-port/src/aiplayer.cpp`
  (`SelectStrategy`, `:3719-4089`), `origins/max-cpp-port/src/continent.cpp`.
- Layer design: [strategic-layer-design.md](strategic-layer-design.md) §3.2–3.4;
  the score rules: `game-client/crates/max_drivers/src/strategy/rules.rs`
  (`score_strategies`); the geography projection:
  `game-client/crates/max_drivers/src/strategy/geography.rs`.
- The oracle study: [strategies-oracle.md](strategies-oracle.md) §2 (selection),
  §3.6 (expansion plants — the Sea↔SHIPYARD / Air↔AIRPLT links).
- The gap register: [strategic-layer-gaps.md](strategic-layer-gaps.md) §2
  (`CG-*`); terminology: [glossary.md](glossary.md).

---

## 1. Oracle — what `SelectStrategy` already reads from the map

`AiPlayer::SelectStrategy` (`aiplayer.cpp:3719-4089`) scores the ten strategies
once per match. Every map factor it uses is a **continent** property; the raw
water ratio is never computed.

### 1.1 The map model (the only "water" handling)

`aiplayer.cpp:3727-3744` builds an `AccessMap` of the whole map:

| Surface type | AccessMap value |
|---|---|
| `SURFACE_TYPE_LAND` | `0x02` |
| `SURFACE_TYPE_WATER`, `SURFACE_TYPE_COAST` | `0x01` (merged) |
| everything else (air/none) | `0x00` |

This is a **binary land/water split used only to seed the continent flood
fill**. Water and coast are merged; no count, ratio or density is derived from
them. There is no `water_ratio` anywhere in the oracle.

### 1.2 Continent construction

- **Continents** — every land cell seeds an 8-connected flood fill; the fill is
  kept only when `IsViableContinent(false, team)` holds, i.e. the mass has a
  4×4 flat landing site **without** the proximity check
  (`aiplayer.cpp:3746-3757`; `continent.cpp:49-75` `IsViableSite`,
  `continent.cpp:121-133` `IsViableContinent`). «Viable» = has a 4×4 flat
  landing site.
- **Size** — `Continent::GetContinentSize` (`continent.cpp:109`) is the land
  cell count of the mass; it feeds the size gates and the landing roll, but
  only the **bbox** and the **isolation flag** reach the strategy scores.

### 1.3 Continent count / close-proximity size / viability → scores

The three geographic quantities the scores consume are `count` (viable
continents), `close` (`IsCloseProximity` — a **size** test, not enemy
proximity) and `isolated` (`TestIsolated`):

- `Continent::IsCloseProximity` (`continent.cpp:113-119`): the bounding box
  fits within `2 × proximity_range` on **both** axes — i.e. a **small**
  continent.
- `Continent::TestIsolated` (`continent.cpp:146-221`): a cost-limited
  (≤ 24) 8-direction flood inside the `bounds ± 6` zone that fails to reach
  another continent's land (`continent.cpp:202-204`). It returns early for
  non-close continents (`continent.cpp:147-153`), so **isolated ⊆ close**.
  This is a *gap-separation* notion (a small land mass cut off from the rest),
  not a water-abundance notion.

The score table (`aiplayer.cpp:3845-3880`):

| Strategy | Score | Source |
|---|---|---|
| Missiles | `count` | `:3845` |
| Defensive | `count` (Apprentice+); again `count` (Average+ when TankHorde not forced) | `:3847-3849`, `:3851-3852` |
| ScoutHorde | `1` when `isolated > 0`, else `count`; ×2 on Master+, ×2 on God | `:3854-3867` |
| Air | `2 × close` | `:3870` |
| Espionage | `count` (Expert+) | `:3872-3874` |
| Sea | `2 × isolated` | `:3876` |
| FastAttack | `count − close` | `:3878` |
| CombinedArms | `2 × (count − close)` | `:3880` |
| TankHorde | a **single-large-continent force**, see below | `:3765-3804` |

- **TankHorde force** (`aiplayer.cpp:3765-3804`, `opponent ≥ Average`): the
  largest continent is measured; every continent under the gate
  `largest ≤ 80 || this ≥ 80` is examined; a non-viable one poisons the score
  to 100; only when the score ends at exactly 1 is TankHorde forced to
  **1/6/12/24** (Average/Expert/Master/God). This is the oracle's «one big
  land mass → armor» signal.
- **Viable list filter** (`aiplayer.cpp:3807-3830`): keep only
  `IsViableContinent(true)`; when the largest > 80 cells, drop all continents
  < 80 cells. This keeps `close`/`isolated`/`count` honest on large-land maps.

### 1.4 Continent filters for Sea / Air / land (post-selection)

After the roll (`aiplayer.cpp:3957-3982`):

| Strategy | Continent filter |
|---|---|
| Sea | keep only `isolated` continents (`:3958-3964`) |
| FastAttack / CombinedArms | drop `close` (small) continents (`:3966-3973`) |
| Air | keep only `close` (small) continents (`:3975-3981`) |

### 1.5 The oracle's answer in one sentence

`SelectStrategy` decides from **continent count, continent bbox size and
isolation** only. Water exists solely as the binary `water|coast → 0x01` map
used to cut land masses apart; **there is no water ratio, no land ratio, no
average continent size, and no «block Sea when there is no water» gate**. Sea
is scored `2 × isolated` — positive even on a waterless map whose land is
split into separated patches.

---

## 2. Port — what is live in the strategic layer, what is absent

The driver layer recomputes the oracle's geography from the **public**
`ViewMap.surface` (terrain is not fogged — `observer.rs:152-166`), because it
may not read `AiState` (CG-5, N9, N12).

### 2.1 Live map factors

`rules.rs::score_strategies` (`rules.rs:173-205`) builds the same table as the
oracle over the `Geography` projection (`geography.rs`):

| Strategy | Score (live) | Geography input | Oracle |
|---|---|---|---|
| Missiles | `count` | `viable_count()` | `:3845` |
| Defensive | `count` | `viable_count()` | `:3847-3849` |
| ScoutHorde | `1` if `isolated > 0` else `count` | `isolated_count()` | `:3854-3859` |
| Air | `2 × close` | `close_count()` | `:3870` |
| Sea | `2 × isolated` | `isolated_count()` | `:3876` |
| FastAttack | `count − close` | `viable_count()`, `close_count()` | `:3878` |
| CombinedArms | `2 × (count − close)` | `viable_count()`, `close_count()` | `:3880` |
| TankHorde | own Tank count (proxy) | own units | CG-4 degradation |
| Espionage | own Infiltrator count (proxy) | own units | CG-4 degradation |

`Geography` (`geography.rs`) reproduces the three oracle primitives faithfully:

- `ContinentShape { size, bounds, isolated }` (`geography.rs:42-60`) — `size`
  is the cell count (`component.len()`), `bounds` the bbox;
  `is_close` (`:54-59`) is `continent.cpp:113-119`.
- `has_viable_site` (`geography.rs:232-266`) — the 4×4 flat site of
  `continent.cpp:121-133`.
- `test_isolated` (`geography.rs:274-352`) — the cost-limited flood of
  `continent.cpp:146-221`.
- `viable_count`/`close_count`/`isolated_count` (`geography.rs:190-215`).

### 2.2 Absent map factors (the gap this document closes)

| Factor | Status | Consequence |
|---|---|---|
| **water ratio** (water+coast cells / total) | **absent** — never counted, in the oracle or the port | Sea is `2 × isolated` even on a waterless map; a water-dominated map gets no Sea boost |
| **average continent size** | **absent** — `ContinentShape.size` is computed but **dead**: no score reads it | the «many small islands vs one big land» distinction is carried only by the bbox `close` test |
| **total/max land size** | **absent** — only the `close` bbox and the `≥ 80` list filter (oracle) touch size | no explicit «huge land → Tank/Land» signal |
| **«block Sea without water» gate** | **absent** — no water test anywhere | Sea can be chosen on a pure-land map and then build SHIPYARDs (`strategies-oracle.md` §3.6) that have no water to use |
| TankHorde single-large force | **degraded** — the difficulty (`opponent`) is not in `DriverConfig` (CG-4), so the oracle's 1/6/12/24 force is replaced by the own-Tank-count proxy | the «one big continent → armor» signal is lost on the driver side |

Note: the water ratio and the average/max size are **not** new CG entries —
both are derivable from the public surface bytes the view already carries
(`observer.rs:152-166`, `geography.rs:89-97`). This is the same Fair Play class
as CG-5 (terrain is public). They are a pure geography addition, not an
observation gap.

---

## 3. Proposal — explicit map signals → strategy weights

### 3.1 The signals (computed in `geography.rs`, all from the public surface)

| Signal | Definition | Where it comes from |
|---|---|---|
| `W` — water ratio | `(water|coast cells) / (width × height)`, integer per-mille (`w‰`) | new count over `view.map.surface`; water = `Surface::WATER`, coast = `Surface::COAST` (`surface.rs:22-26`) |
| `N` — `land_continents_count` | `viable_count()` | exists (`geography.rs:190`) |
| `C` — small continents (`close`) | bbox ≤ 2×14 on both axes | exists (`close_count`) |
| `I` — isolated continents | `test_isolated` flag | exists (`isolated_count`) |
| `L` — large continents | `N − C` | exists |
| `S̄` — `avg_continent_size` | mean of `ContinentShape.size` | new (the `size` field already exists — free) |
| `Smax` — `max_continent_size` | max of `ContinentShape.size` | new (free) |

Determinism note: keep `W` as an integer per-mille and `S̄` as an integer mean —
no floats enter `StrategyScores` (the scores are `i32`/`u16`, `rules.rs:180-202`).

### 3.2 The rule table — signal → strategy → weight/rule

Initial weights are tunable data, to be measured in the training harness
(R1–R8 / M1–M5) before shipping — the same discipline as the A3 pressure
numbers (`rules.rs:67-70`). «oracle» = transcribed from `aiplayer.cpp`;
«improvement» = a conscious addition where the oracle has no signal.

| # | Map signal | Strategy | Weight / rule | Basis |
|---|---|---|---|---|
| 1 | `W < 100‰` (no/negligible water) | Sea | `score = 0` — block Sea (waterless map cannot use shipyards) | **improvement** (oracle has no water test; its `2 × isolated` can fire on separated land) |
| 2 | `W ≥ 100‰` **and** `I > 0` | Sea | `Sea = 2 × I + ⌊(W − 100)/100⌋`, bonus capped at +4 | oracle `:3876` base + **improvement** boost |
| 3 | `C` small continents | Air | `Air = 2 × C` (keep) | oracle `:3870` |
| 4 | `S̄ ≤ 64` **or** `N ≥ 4` (many small continents) | Air | `Air += 1` (Air crosses the gaps) | **improvement** (same intuition as `:3870`, refined with real cell size) |
| 5 | `N == 1` **and** `Smax ≥ 80` | TankHorde | `TankHorde = 4` — the CG-4 substitution for the oracle's 1/6/12/24 difficulty force | oracle `:3765-3804` (difficulty absent → CG-4) |
| 6 | `L ≥ 1` (large land present) | FastAttack | `FastAttack = L` (keep) | oracle `:3878` |
| 7 | `L ≥ 1` | CombinedArms | `CombinedArms = 2 × L` (keep) | oracle `:3880` |
| 8 | `Smax ≥ 160` (one huge land mass) | TankHorde / FastAttack / CombinedArms | `+= 1` to each (the «big land → armor» reinforcement) | **improvement** (the oracle's size gate `:3765-3784` is the same intuition) |

Rules 1, 2, 4, 5, 8 are **new**; rules 3, 6, 7 are the existing oracle table,
listed for completeness and left unchanged.

Effect summary:

- **Sea** fires only with real water (rule 1) and strengthens as the map gets
  wetter (rule 2) — water-dominated and island maps now pick Sea, pure-land
  maps never do.
- **Air** strengthens on maps with many small continents (rules 3, 4) — the
  island/archipelago case the oracle's `2 × close` already favored, now also
  sized by real cell count.
- **Tank/Land** (TankHorde, FastAttack, CombinedArms) strengthens on big
  single-land maps (rules 5, 6, 7, 8) — the large continental map case.

### 3.3 What to change (for the Developer)

All changes are in `max_drivers/src/strategy/` only; the builtin
`strategy_choice.rs` is untouched (N1).

1. **`geography.rs` — add the three facts to `Geography`** (struct at
   `:65-68`):

   - `water_per_mille: u32` — one pass over `view.map.surface`
     (`from_view`, `:76-187`): count cells with
     `surface & Surface::WATER.bits() != 0 || surface & Surface::COAST.bits() != 0`,
     then `count * 1000 / cells` (integer).
   - `average_continent_size: u32` — mean of `ContinentShape.size` over
     `continents` (the field is already populated, `:45`, `:157`).
   - `max_continent_size: u32` — max of `ContinentShape.size`.

   Add accessors next to `viable_count`/`close_count`/`isolated_count`
   (`:190-215`); the empty/default geography returns `0` for all three
   (missing data degrades a score, never correctness — `strategic-layer-design.md` §5).

2. **`rules.rs` — extend `score_strategies`** (`:173-205`), after the existing
   raw table (`:182-190`), applying the §3.2 rules:

   - rule 1/2: gate and boost Sea from `geography.water_per_mille()` and
     `isolated_count()`.
   - rule 4: `Air += 1` from `average_continent_size()` / `viable_count()`.
   - rule 5: `TankHorde = 4` from `viable_count() == 1 && max_continent_size() ≥ 80`.
   - rule 8: `+= 1` to TankHorde/FastAttack/CombinedArms from
     `max_continent_size() ≥ 160`.

   Keep the pressure nudges (census + events, `:192-193`) additive and capped
   as today (`PRESSURE_CAP`, `:70`).

3. **Constants** — add to `rules.rs` near `CENSUS_FRESH_TURNS`/`PRESSURE_CAP`
   (`:67-70`) as tunable `StrategySettings` data:

   ```rust
   pub const WATER_MIN_PER_MILLE: u32 = 100;   // rule 1: below → Sea = 0
   pub const SEA_WATER_BONUS_DIVISOR: u32 = 100; // rule 2: +1 per extra 100‰
   pub const SEA_WATER_BONUS_CAP: i32 = 4;     // rule 2 cap
   pub const AIR_MEAN_SMALL_CELLS: u32 = 64;   // rule 4: S̄ ≤ this
   pub const AIR_MANY_CONTINENTS: u32 = 4;     // rule 4: N ≥ this
   pub const TANK_SINGLE_LARGE_CELLS: u32 = 80; // rule 5
   pub const HUGE_LAND_CELLS: u32 = 160;        // rule 8
   pub const TANK_SINGLE_LARGE_SCORE: i32 = 4;  // rule 5 (CG-4 substitution)
   ```

4. **Document the CG-4 dependency** — rule 5 is a stand-in. A faithful
   TankHorde force needs the difficulty class; when `CG-4` closes (an
   `opponent` field in the slot settings, `strategic-layer-gaps.md` §2), replace
   the constant `TANK_SINGLE_LARGE_SCORE` with the oracle's 1/6/12/24 scaling.
   Until then, record the substitution (do not fake the difficulty).

5. **Tests** — unit tests for the new `Geography` accessors in
   `geography.rs` (`#[cfg(test)]`); score-rule tests for each new rule in the
   strategy-layer test file (the §5/§6 two-run determinism pattern stays
   green — the new rules are pure and RNG-free).

---

## 4. Open items

1. **Weight calibration** — the §3.2 numbers are initial values; the training
   harness (R1–R8 / M1–M5) must measure them before the layer ships as the
   default. Until then the layer stays opt-in (default off, per
   `strategic-layer-design.md` §7.1).
2. **CG-4** — the difficulty class closes rule 5 fully (see §3.3 item 4).
3. **`proximity_range` substitution** — the layer already uses
   `DEFAULT_PROXIMITY_RANGE = 14` (`geography.rs:36`); a mission override
   shifts the `close`/`isolated` thresholds and therefore rules 3, 5 and 8.
   The training harness should measure it (the existing note at
   `geography.rs:25-29`).
