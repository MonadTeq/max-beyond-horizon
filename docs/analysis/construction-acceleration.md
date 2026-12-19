# Construction acceleration — oracle vs port

How the original (and the port) let builders finish a building in fewer turns,
and how to make the AI accelerate when the complex is flush. Cross-checked
against the Klei C++ oracle (`origins/max-cpp-port/`) and the Rust port
(`game-client/crates/max_core/`). For every question: the oracle behaviour with
`file:line`, the port status with `file:line`, and what to change.

Sources:

- Oracle — `origins/max-cpp-port/src/taskcreatebuilding.cpp`,
  `taskcreateunit.cpp`, `unitinfo.cpp`, `buildmenu.cpp`, `cargo.cpp`,
  `game_manager.cpp`, `ai.cpp`.
- Port — `game-client/crates/max_core/src/ai/tasks/create/*`,
  `production/*`, `victory/production.rs`, `victory/consumption.rs`,
  `game/economy.rs`.

---

## 1. Oracle — how the original speeds construction up

### 1.1 The speed parameter is `build_rate` (the ORDER_BUILD knob), not extra builders

Acceleration is a single per-builder multiplier, not a builder count.

- `UnitInfo::build_rate` — `unitinfo.cpp:157,246` (constructor init `1`),
  `SetBuildRate`/`GetBuildRate` `unitinfo.cpp:3432-3434`.
- It is persisted and sent on the wire: `remote.cpp:89-90,490-515`,
  `unitinfo.cpp:2507-2515` (on load `build_rate == 0 → 1`).
- The build menu offers exactly three rates — `build_rate_x1/x2/x4`
  (`buildmenu.cpp:80-82`), set on click at `buildmenu.cpp:314-327`.

There is no "speed" field on `ORDER_BUILD` itself: `BuildOrder`
(`unitinfo.cpp:1380-1389`) only fixes `build_time` and then issues
`ORDER_BUILD`/`ORDER_STATE_INIT`; the speed lives in `build_rate`, which the
order machine reads.

### 1.2 Per-turn progress: `build_time -= build_rate`

`GameManager_SpawnNewUnits` (`game_manager.cpp:8076-8094`) runs once per turn for
every unit whose `build_time != 0` and that is not halted:

```cpp
if (build_time <= GetBuildRate()) { build_time = 0; SpawnNewUnit(); }
else                              { build_time -= GetBuildRate(); }
```

So `build_time` is a countdown and `build_rate` is how many "build units" one
turn consumes. `build_time` is initialised to
`BuildMenu_GetTurnsToBuild(unit_type, team)` (`buildmenu.cpp:688-727`), which is
`ATTRIB_TURNS` with the computer-difficulty multiplier (`Master` ×4/5, `God`
×2/3, `Clueless` ×5/4, `quick_build` → 1); it is fixed in `BuildOrder`
(`unitinfo.cpp:1382`) and `Build` (`unitinfo.cpp:1709`).

### 1.3 The cost of speed is raw material, not energy

`Cargo_GetRawConsumptionRate(unit_type, rate)` (`cargo.cpp:140-…`) is the only
resource that scales with `build_rate`:

- rate 1 → multiplier 1, rate 2 → 4, rate 4 → 12 (`cargo.cpp:144-156`);
- `ENGINEER`/`CONSTRCT` → ×2, `SHIPYARD`/`LANDPLT`/`AIRPLT`/`LIGHTPLT` → ×3,
  `TRAINHAL` → ×1 (`cargo.cpp:158-…`).

Concretely a constructor/engineer pays **2 / 8 / 24 raw per turn** at
1×/2×/4×; a factory pays **3 / 12 / 36**. This is the "spend raw material to
accelerate" mechanic — the raw cost is superlinear, so 4× finishes the build in
a quarter of the turns for ~3× the total raw.

Power, fuel, life and gold are **not** affected by speed: they are charged at a
fixed per-building rate in `Cargo_ApplyUnitConsumption`
(`cargo.cpp:132-138`). There is no `SpendSpeedUp`/`accelerate` resource in the
oracle — acceleration is solely "more raw per turn".

### 1.4 The rate is self-capped by the builder's own cargo

`BuildMenu_GetMaxPossibleBuildRate(unit_type, build_time, storage)`
(`buildmenu.cpp:729-794`) returns 1/2/4 given the remaining `build_time` and the
builder's `storage`. `UnitInfo::UpdateProduction` (`unitinfo.cpp:2904-2915`)
then cuts the rate every turn and charges the storage:

```cpp
build_rate = min(build_rate, BuildMenu_GetMaxPossibleBuildRate(...));
storage   -= Cargo_GetRawConsumptionRate(unit_type, build_rate);
```

A builder that did not carry enough raw silently drops back to a lower rate (and
in the oracle may even go negative — the port forbids that, see §2).

### 1.5 AI acceleration trigger — the constructor (`TaskCreateBuilding`)

`TaskCreateBuilding::BeginBuilding` (`taskcreatebuilding.cpp:192-284`), rate
decision at `:215-225`:

```cpp
if (opponent >= OPPONENT_TYPE_AVERAGE &&
    (unit_type == MININGST ||
     (builder->storage >= ATTRIB_STORAGE - 2 &&
      !TaskManager_NeedToReserveRawMaterials(team))))
    builder->SetBuildRate(2);
else
    builder->SetBuildRate(1);
```

The constructor accelerates to **2× only** when: the opponent is at least
Average, and it builds a mining station, or its **own cargo is near-full**
(within 2 of `ATTRIB_STORAGE`) while the team does not need to hold raw back.
`TaskManager_NeedToReserveRawMaterials` (`ai.cpp:434-469`) returns `false` as
soon as any raw-cargo building is full, otherwise a raw-balance heuristic
(`sum − consumption < 0`). It is a stock trigger on the builder's own cargo,
never a profit trigger, and it never uses 4×.

### 1.6 AI acceleration trigger — the factory (`TaskCreateUnit`)

`TaskCreateUnit::WaitForMaterials` (`taskcreateunit.cpp:317-337`), rate decision
at `:322-328`:

```cpp
if (materials.raw > 100 && opponent >= OPPONENT_TYPE_AVERAGE)
    builder->SetBuildRate(2);
else
    builder->SetBuildRate(1);
```

`materials` is the **factory complex's** cargo (`taskcreateunit.cpp:219`,
`GetCargoInfo`). Stock trigger on the complex raw stock `> 100`, 2× only, no
profit term.

### 1.7 Multiple builders on one site — does not exist

`TaskCreateBuilding` holds a single builder slot (`SmartPointer<UnitInfo>
builder`). `AddUnit` (`taskcreatebuilding.cpp:588-603`) accepts the first
compatible builder and logs `"Already have builder."` for any second one
(`:601`). There is no build-progress-per-builder summation: one site, one
builder, and the only speed knob is `build_rate`. Task items (a) "several
builders each add progress" and (d) "TaskCreateBuilding multiple builders" are
therefore answered **absent in the oracle**.

---

## 2. Port — what exists and what is missing

### 2.1 Present (ported 1:1)

- Fields `build_time` (`u8`) / `build_rate` (`u16`) — `unit.rs:281`, default `1`
  (`unit.rs:448`), `build_rate == 0 → 1` on load (`game/construct.rs:261-262`).
- `max_possible_build_rate` — `production/build_rules.rs:347` (1:1 with
  `buildmenu.cpp:729`).
- `cost_per_turn` / `cargo_raw_consumption_rate` — `production/build_rules.rs:272`,
  `victory/consumption.rs:7`.
- Turn decrement `build_time <= build_rate → spawn; else -= build_rate` —
  `production/manager_production.rs:227-233`.
- Mobile-builder per-turn charge + rate cap (`UpdateProduction`) —
  `game/economy.rs:296-348`; a short-cargo builder is marked `build_paused`
  instead of going into C++ debt (`:341-346`).
- Factory rate clamp — `production/manager_queue.rs:103-128`.
- AI constructor 2× trigger — `ai/tasks/create/create_building_work.rs:155-174`
  (1:1 port of §1.5).
- AI factory 2× trigger — `ai/tasks/create/create_unit.rs:128-142` (1:1 port of
  §1.6).

### 2.2 Missing / divergent

1. **The AI never selects 4×.** The whole ladder (1/2/4) is implemented and the
   player UI uses it, but both AI decision sites hard-code `2 : 1`.
2. **No profit trigger.** The oracle has none, and the port neither. The
   primitive already exists — `cargo_get_net_production` and
   `cargo_get_net_production_for_total` (`victory/production.rs:17-123`) compute
   each member's net raw per turn (a powered mine produces
   `raw_mining × difficulty / 4`, consumers subtract) — but nothing sums it into
   a "complex profit" and nothing feeds it into the rate decision.
3. **The constructor trigger reads the builder's own cargo, not the complex
   stock.** `create_building_work.rs:160-166` reads `info.storage`. The owner's
   "the complex has a lot of raw" is not a trigger for mobile builders.
4. **The material fetch is computed at 1×.** Both `check_materials`
   (`ai/tasks/create/production.rs:109-110`) and `create_building_request_materials`
   (`create_building_work.rs:211-212`) demand
   `turns_to_build × cargo_raw_consumption_rate(builder, 1)`. A builder that is
   accelerated to 2×/4× has not fetched enough raw, so
   `max_possible_build_rate` claws the rate back every turn. "The builder takes
   the resources and builds accelerated" is therefore not wired: the fetch and
   the rate are computed independently at 1×.

---

## 3. Conclusion — how to implement the owner's acceleration

The owner asks: accelerate when the **complex's material profit is high** OR
**the complex holds a lot of raw**, with the builder taking those resources and
building faster. This is an **enhancement beyond the oracle** (the oracle is a
2×-only stock trigger, never profit, never 4×) and must be a conscious, flagged
decision — like the 80%-storage and builder-floor rules in
`economy-placement-rules.md`.

### 3.1 Mechanic — reuse, do not invent

Nothing new is needed in the order machine: the `build_rate` ladder 1/2/4, the
`build_time` countdown, the raw cost and the storage cap are all ported. The only
changes are **when the AI picks 2×/4×** and **how much raw the builder fetches**.

### 3.2 Trigger — a profit-or-stock rate ladder (new)

Replace the `2 : 1` ternary in both decision sites with a ladder:

1. Compute the complex's material profit per turn:
   `Σ cargo_get_net_production_for_total(state, member, false).raw` over the
   builder's complex stationary members (`victory/production.rs:96-123`) — mines
   produce, powered buildings subtract. Call it `profit_raw`.
2. Compute the stock: `complex_raw_materials(state, team, complex)`
   (`production/construction_site.rs:736-742`), and the builder's own
   `info.storage`.
3. Pick the highest rate the builder can sustain:
   - `4×` if (`profit_raw ≥ P` OR `stock ≥ S4`) and the cargo can cover it;
   - `2×` if (`profit_raw ≥ p` OR `stock ≥ S2`);
   - else `1×`.
   Clamp by `max_possible_build_rate(unit_type, build_time, storage)`
   (`production/build_rules.rs:347`) so a large build never exceeds its own
   affordability — the per-turn cap in `game/economy.rs:300-307` already
   enforces this on the tail anyway.
4. Keep the oracle guards (`opponent ≥ Average`,
   `!need_to_reserve_raw_materials`) so weak opponents never accelerate and raw
   is not spent when it must be held back.

Thresholds `P/S4/p/S2` are owner policy; the oracle has no profit value to copy.
Recommended anchors: reuse the oracle's `complex raw > 100` as the stock
threshold, and add the profit OR-branch on top.

### 3.3 Material fetch — the real fix ("builder takes resources and builds fast")

In `check_materials` and `create_building_request_materials`, replace the 1×
demand with the demand of the **chosen** rate:

- `turns_and_consumption(state, builder, unit_type, rate)`
  (`production/build_rules.rs:298-340`) already returns `(turns, total raw)`
  at a rate, or equivalently `turns_to_build × cargo_raw_consumption_rate(builder, rate)`.
- The fetch is naturally bounded by the builder's `ATTRIB_STORAGE`
  (`CONSTRCT` 60, `ENGINEER` 40 — `unit_values_tables.in:107,131`): at 4× a
  constructor consumes 24 raw/turn, so it can carry at most two full 4× turns
  per load. Fetch the accelerated demand, and let the per-turn cap finish the
  job. This is what makes "builder takes the complex's raw and builds
  accelerated" hold — otherwise the rate is silently reduced back to 1×.

### 3.4 What to change (concrete)

1. `ai/tasks/create/create_building_work.rs:155-172` — replace the 2/1 ternary
   with the §3.2 ladder; read `complex_raw_materials` and the profit sum in
   addition to `info.storage`.
2. `ai/tasks/create/create_unit.rs:128-135` — same ladder for factories
   (stock `> 100` is the existing anchor; add the profit OR-branch and allow 4×).
3. `ai/tasks/create/create_building_work.rs:211-212` and
   `ai/tasks/create/production.rs:109-110` — fetch the demand at the chosen rate
   (§3.3).
4. Optional helper: add `complex_raw_profit(state, team, complex) -> i32` next to
   `complex_raw_materials` (`production/construction_site.rs`), summing
   `cargo_get_net_production_for_total(...).raw`.
5. Tests and CRC: extend `production_tests`/`construction_economy` with the rate
   ladder and the fetch-at-rate cases; the AI-vs-AI CRC
   (`phase5_ai_determinism`) must be re-pinned, because the rate choice changes
   the deterministic timeline.
6. Flag for the owner: this is a non-oracle enhancement — the oracle never uses
   4× and has no profit trigger. It must be approved as a deliberate deviation.

---

## Summary

| # | Question | Oracle | Port | Action |
|---|---|---|---|---|
| 1 | Several builders per site (a, d) | none — single `builder`, `"Already have builder."` (`taskcreatebuilding.cpp:588-603`) | single builder | none (not a feature) |
| 2 | Spend raw/energy to accelerate (b) | raw only, superlinear: `Cargo_GetRawConsumptionRate` (`cargo.cpp:140`); power/fuel/life/gold fixed | `cargo_raw_consumption_rate` (`victory/consumption.rs:7`) | reuse |
| 3 | ORDER_BUILD speed parameter (c) | `build_rate` 1/2/4, `build_time -= build_rate` (`game_manager.cpp:8076-8094`) | `manager_production.rs:227-233` | reuse |
| 4 | AI acceleration trigger | 2× only: constructor cargo near-full (`taskcreatebuilding.cpp:215-225`), factory complex raw > 100 (`taskcreateunit.cpp:322-328`) | 1:1 (`create_building_work.rs:155`, `create_unit.rs:128`) | extend to profit/stock ladder, allow 4× |
| 5 | Fetch materials at the accelerated rate | 1× only (`taskcreatebuilding.cpp:1057-1058`) | 1× only (`create_building_work.rs:211`, `production.rs:109`) | fetch at the chosen rate |

---

## 4. Implementation — 2026-12-19

**Thresholds chosen (owner policy, not oracle values).** The stock 2× anchor is
the oracle factory value `materials.raw > 100` (`taskcreateunit.cpp:322-328`),
kept verbatim; the 4× stock anchor is twice that (`> 200`). The profit anchors
are net raw per turn of the complex: `≥ 10` for 2× and `≥ 20` for 4×. The
thresholds and the pure ladder live in
`production::construction_acceleration_rate` (`production/build_rules.rs`) so
the built-in AI and the reference tree share one policy.

**Built-in AI (`max_core`).**
`production::complex_raw_profit` sums
`cargo_get_net_production_for_total(...).raw` over the complex stationary
members. `create_building_build_rate` and `create_unit_build_rate` (the
`TaskCreateBuilding` and `TaskCreateUnit` decision sites) keep the oracle 2×
triggers and guards (`opponent ≥ Average`; the raw reserve for the new ladder)
and add the profit/stock ladder, clamped by `max_possible_build_rate` (the
mobile builder from a full cargo, the factory by the complex's ability to pay
the accelerated turn). A mobile builder without a complex uses the complex of
the nearest raw-material building — the pool `TaskGetMaterials` fetches from.
`check_materials` and `create_building_request_materials` compute the fetch at
the chosen rate (`construction_demand`, the whole cascade from a full cargo) and
pass the **whole** demand to `TaskGetMaterials` as the oracle does
(`TaskGetMaterials(this, *builder, resource_demand)`); the previous request
passed the *missing* amount while the task tests `storage ≥ materials_needed`
and transferred `materials_needed - storage`, so a partial cargo dropped the
fetch task immediately.

**Reference tree (`max_drivers`).** `bt::tree::acceleration` implements the same
basis from the observation: the complex stock is the sum of the stationary
raw-cargo members' storage plus the builder's own cargo; the net raw profit is
the powered mines' `raw_mining × difficulty / 4` (Average 4, Master 5, God 6);
the reserve guard mirrors `TaskManager_NeedToReserveRawMaterials`. The mobile
builder fetch (`supply_builder`) and the active-builder top-up use the demand at
the chosen/current rate; the factory build orders in `economy`, `defense` and
`builder_pool` set the ladder rate. The match difficulty reaches the tree
through the blackboard `opponent` field written by `BtDriver::tick`.

**Tests.** `ai::tasks::create::production::tests`:
`a_builder_accelerates_on_a_large_complex_stock`,
`a_builder_accelerates_on_a_high_complex_profit`,
`a_builder_stays_at_the_normal_rate_without_surplus`,
`the_factory_rate_follows_the_profit_or_stock_ladder`.
`bt_training`: `a_builder_accelerates_on_a_large_complex_stock`,
`a_builder_keeps_the_normal_rate_without_surplus`.

**CRC triage.** Only the `production` row of `phase5_ai_determinism` moved, and
only its AI state digest: `0xEBA4` → `0x302A` (`state_checksum` `0xE04B` and
`replay_digest_crc` `0x4E66` unchanged). At the pin round the LightVehiclePlant
plan has the constructor on 12 raw against a 20 raw 1× demand; the old request
passed the missing 8 and the task removed itself, while the whole-demand request
(task 50, `materials_needed = 20`) is live in the snapshot. No unit moved or
changed orders. The other five rows, the phase-4 CRC pins and the goldens are
unchanged.

**Observation (same 100-turn harness, seed 20261217, Average).** The expansion
mine now finishes on turn 12 instead of turn 18 (both teams); the constructor
material basis is 100 complex raw + 60 cargo = 160 (above the 2× stock anchor,
below the 4× one) and the single mine produces 5 raw/turn (below the 10 profit
anchor), so the ladder's stock step and the oracle mining-station trigger both
select 2× (the 4× step and the profit trigger are pinned by the focused tests).
The 2× mine consumes 48 raw instead of 24, so the base has less raw for
the later Habitat/EcoSphere/AirUnitsPlant plans and ends with fewer structures
and units than the unaccelerated control (RED 15 / GREEN 15 versus 17 / 16).
This is the superlinear raw cost of the oracle mechanic; the reserve heuristic
did not hold raw back because the stock was above its threshold. The detailed
run is in `docs/qa/ai-vs-ai-observation-2026-12-17.md` §10.

---

## 5. Raised thresholds and critical-threat countermeasures — 2026-12-19

The owner restricted acceleration to **overabundance or a critical threat**. The
first ladder accelerated on a merely comfortable stock (the base's 160 raw was
enough for the 2× mine) and, through the oracle triggers, even without any
surplus; the extra raw then starved the Habitat/EcoSphere plans. The new policy
removes the unconditional triggers and raises both ends of the ladder.

### 5.1 New thresholds (owner policy, not oracle values)

| Rate | Complex net raw profit per turn | Complex raw stock |
|---|---|---|
| 4× | `≥ 40` | `> 300` |
| 2× | `≥ 20` | `> 200` |
| 1× | below both | below both |

The constants live in `production/build_rules.rs`
(`ACCELERATION_PROFIT_2X/4X`, `ACCELERATION_STOCK_2X/4X`); the shared
`construction_acceleration_rate` ladder keeps the OR of the two surplus
dimensions, exactly as in §3.2, with the raised values. The stock basis is the
stationary raw members of the complex plus the builder's own cargo; the profit
is the complex net raw production.

### 5.2 Only surplus or threat

The oracle's unconditional 2× triggers are **removed** from the AI rate
decisions: a `MiningStation` is no longer 2× by type, a near-full builder cargo
is no longer 2× by itself, and a factory complex above `100` raw is no longer
2× by itself. All three are covered by the raised ladder only when the complex
really is in surplus. The callers keep the difficulty gate (`opponent ≥
Average`), the oracle raw-reserve guard, and the `max_possible_build_rate` /
complex-affordability clamps.

### 5.3 Critical-threat trigger (reference tree)

The reference tree reads the defense conjuncture (`max_drivers`), which owns the
`ThreatConjuncture`, the per-type defense weights and the alarm. A threat type
`T` is **critical** when either:

- `dominant_threat()` is `Some(T)` **and** its defense weight reaches the
  conjuncture's per-type alarm weight (`ALARM_TYPE_WEIGHT = 8`), or
- the `AlarmSignal` recorded for the **current turn** names `T`
  (`ThreatConjuncture.alarm`; a stale alarm is not active).

The weight floor is deliberate: a merely spotted enemy yields a low dominant
weight, and accelerating every countermeasure on such a suspicion would change
the routine defense pacing (and the QA golden scenarios). The conjuncture's
alarm fires at the same per-type weight, so "critical" has one meaning in both
branches.

The countermeasure construction a critical threat accelerates is the owner's
mapping:

| Active threat | Accelerated construction |
|---|---|
| Ground | `GunTurret` (built by an Engineer) |
| Naval | `GunTurret` (built by an Engineer) |
| Air | `AntiAir` (built by an Engineer) |
| Infiltration | `TrainingHall` (Constructor), `Infantry` / `Infiltrator` (TrainingHall factory) |

At an active threat the rate is **at least 2×**, without a material surplus
(`with_critical_threat` in `production/build_rules.rs`; the constant
`COUNTERMEASURE_THREAT_RATE = 2`). It overrides the reserve guard: a critical
threat needs the countermeasure now, and the fetch is computed at the chosen
rate (`supply_builder` / `construction_demand`). A real surplus still selects
4× through §5.1. The affordability clamp remains: a factory that cannot pay the
2× turn falls back to 1×.

The built-in AI (`max_core`) has no conjuncture state (it is the driver layer's
data), so its rate decision uses the raised surplus ladder only; its
defense-reserve planning is unchanged by this task. The reference tree is the
layer that integrates the threat trigger.

### 5.4 Tests

- `max_core::ai::tasks::create::production::tests`:
  `a_builder_accelerates_on_a_large_complex_stock` (4×),
  `a_builder_accelerates_on_a_high_complex_profit` (4×),
  `a_builder_stays_at_the_normal_rate_without_surplus` (1×, including the
  removed `MiningStation` trigger),
  `the_factory_rate_follows_the_profit_or_stock_ladder` (4×/1×/1×/4×, including
  the removed `> 100` anchor) and `wait_for_materials_pauses_and_resumes_the_order`
  (120 raw stays 1×).
- `max_drivers::bt_training`: `a_builder_accelerates_on_a_large_complex_stock`
  (4×), `a_builder_keeps_the_normal_rate_without_surplus` (1×),
  `a_ground_threat_accelerates_the_gun_turret` (2×),
  `an_air_threat_accelerates_the_anti_air` (2×),
  `an_infiltration_threat_accelerates_the_training_hall` (2×) and
  `an_infiltration_threat_accelerates_infantry_production` (2×).
- The timing-based behavioral tests moved their round budgets inside the
  default 50-round duration: the 1× construction pacing needs 36 rounds for the
  habitat plan to leave the task list, 48 rounds for the fetch to be observed,
  and 18 rounds for the mine (`phase5_ai_production`). The build-chain test now
  uses the support block (AirUnitsPlant/Habitat) as its continued-planning
  proof; a second mine no longer completes inside the scenario window.
- `qa/scripts/save-load.qa`: the built-in AI's turn-3 roster returned from the
  accelerated 31 units to the normal **29** (the removed conditional triggers);
  the save/load property and the reloaded count stay pinned at 29.

### 5.5 CRC triage

`phase5_ai_determinism`: the strategy, production, combat and recon rows
re-pinned; the factory and research rows did not move. All four rows changed
all three digests because the 500-raw scenario base no longer receives the
removed oracle 2× triggers and its mine/plant construction stays at 1×; the
builder routes and the AI timelines move with it. New pins:
strategy `0xA52F/0x9A38/0xB2F6`, production `0x1093/0x3C01/0xA995`, combat
`0x5E28/0x607F/0x9FA5`, recon `0x1BE3/0x6CC1/0x7096`. The production behavior
test now pins the mine **under construction at 1×** (`build_time = 4` at round
12) instead of a completed mine. The two-run determinism and the six-row
distinctness checks stay green; the golden frames are unchanged (0 drift).

### 5.6 Observation re-run

Same 100-turn harness, seed `20261217`, Average, full-visibility reference tree
(`docs/qa/ai-vs-ai-observation-2026-12-17.md` §11): both expansion mines finish
on turn 18, RED raises the Habitat on turn 29 and the EcoSphere on turn 40, and
GREEN starts the support block with the AirUnitsPlant on turn 44; the match ends
with 17/16 units and 12/11 structures (versus 15/15 units and 10/10 structures
on the accelerated §4 run). Low-weight dominant threats do not trigger the
critical-threat acceleration, so the QA golden frames stay unchanged. Zero
rejected orders, timeouts, fallbacks or failures.
