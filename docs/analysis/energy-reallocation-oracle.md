# Energy reallocation oracle — automatic resource redistribution on a power shortage

Date: 2026-12-07. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust port,
`game-client/crates/`), QA (repro/frames), Coordinator/Reverse Engineer (the priority
contradiction, §8).

Sources of truth (project priority order): **Interplay Oracle** (the original game data,
`origins/max-original/*`, disassembly artifacts `origins/max-original-dasm/*`), then **Klei
Oracle** (`origins/max-cpp-port/src/*` — "file:line"). The oracles were not modified. All
message strings are the `en-US` values of `origins/max-cpp-port/assets/language.json`.

Scope: the exact algorithm of `ProductionManager_OptimizeProduction`
(`production_manager.cpp:830-901`) in the scope of **energy**: how the power deficit is
determined, which producers are switched on/off and in which order, how the missing fuel is
mined at the expense of the other resources, and where the "not enough energy" message
comes from — each step with `file:line`. The last section maps this onto the port and lists
what to change.

> **Priority contradiction (read first).** The owner's bug-3 brief states the reallocation
> order as "raw → fuel **first**, then gold → fuel". The Klei oracle does the **opposite** at
> the top level (`SwapProduction`, `production_manager.cpp:603-611`: `CARGO_GOLD` first, then
> `CARGO_MATERIALS`). The two orders coexist in the oracle in two different functions (§5),
> and the port currently implements the raw-first one. This must be settled against the DOS
> binary before the priority is changed — see §8.1.

---

## Summary

| Step | Oracle rule (Klei, `file:line`) | Port status | What to change |
|---|---|---|---|
| Power deficit = `total.power < 0` | `production_manager.cpp:84-160` (sum), `access.cpp:912-934`, `cargo.cpp:70-138`; producers/consumers per `cargo.cpp:183-271` | `power/totals.rs:233-252` `complex_totals`, `alloc.rs:715-752` `update_resources_total` | correct (do not touch) |
| Producer plan (`count=3` formulas) | `production_manager.cpp:481-549` `OptimizePowerProduction` | `power/industry.rs:22-62` `plan_power_production` | correct, incl. the residual stage (previously missing, now present) |
| Producer on/off + order | `production_manager.cpp:164-197, 551-562` | `power/producers.rs:67-198` `settle_producers` + `set_producer_order` | correct; generators cut first on a fuel shortfall (`producers.rs:158-166`) |
| Fuel reallocation (the swap) | `production_manager.cpp:564-640` `OptimizeCargoProduction` + `:247-306` `SwapProduction`; low-level `allocmenu.cpp:438-523` | `alloc_swap.rs` `optimize_cargo_production`/`swap_production`, `alloc.rs:369-442` `optimize_masked` | **aligned** — the swap path is gold-first (`alloc_swap.rs`, `:603-611`); the free-capacity step keeps raw→fuel→gold (`alloc.rs:432-434`) — §5, §8.3.1 |
| Consumer shutdown order | `production_manager.cpp:877-881` RESEARCH → GREENHSE → COMMTWR → constructions → MININGST | `power/totals.rs:162-166`, `power/industry.rs:166-239` | correct |
| "not enough energy" message | `961d`/`b215` + `7a37`/`f814` ("power"); `0aea`/`ff10` ("fuel"); `production_manager.cpp:308-364, 382-463, 677-711` | `power/industry.rs:363-427` `compose_message`, `production/build_rules.rs:424-439` | present; `BuildError::NotEnoughPower` text is port-specific (§7.2) |

---

## 1. Rates and the balance model

The complex has no "power stock"; power and workers are **balances**, while raw/fuel/gold are
**stocks + per-turn production** (`power.rs:38-43`). The per-unit rates
(`cargo.cpp:183-271`):

| Unit | fuel | power | workers (`life`) | gold |
|---|---|---|---|---|
| `POWERSTN` | +6 consumed | −6 (produces 6) | 0 | 0 |
| `POWGEN` | +2 consumed | −1 (produces 1) | 0 | 0 |
| `SHIPYARD`/`LANDPLT`/`AIRPLT`/`LIGHTPLT`/`TRAINHAL`/`GREENHSE`/`RESEARCH`/`COMMTWR`/`MININGST` | 0 | +1 consumed | — | — |
| `TRAINHAL`/`GREENHSE`/`RESEARCH` | — | — | +1 consumed | — |
| `HABITAT` | — | — | −3 (produces 3) | — |
| `COMMTWR` | — | — | — | +5 consumed |

`total` is built in the `ProductionManager` constructor (`production_manager.cpp:97-160`): for
every complex member, `inventory + net_production` is added per resource, and only **positive**
net production is counted into `net_production` (a producer with a negative power contribution
adds nothing there yet). `total.power` therefore starts as the **consumption side only**;
`OptimizePowerProduction` (§3) then adds the producer output. `Cargo_GetNetProduction`
(`cargo.cpp:70-138`) applies the consumption of a factory under construction
(raw + power + life).

---

## 2. How the power deficit is determined

`ProductionManager_OptimizeProduction` (`production_manager.cpp:830-901`) is the entry point
(every turn, `game_manager.cpp:2058-2076` → `TeamUnits::OptimizeComplexes`,
`teamunits.cpp:170-175`):

1. `Access_UpdateResourcesTotal(complex)` (`:833`, `access.cpp:912-934`) recomputes the complex
   cache `{raw, fuel, gold, power, workers}` from its members.
2. The `while` loop condition (`:847-848`):
   `total.raw < 0 || total.fuel < 0 || total.power < 0 || total.life < 0 || total.gold < 0`.
   **A power deficit is `total.power < 0`**, i.e. the enabled consumers draw more power than the
   enabled producers supply — before any reallocation.
3. `OptimizePowerProduction()` is run before the loop (`:845`) and after it (`:888`), and
   `CheckPowerNeed(0)` re-runs it at the top of every loop iteration (`:849`).

`CheckPowerNeed(amount)` (`:642-664`) is the reusable "can this additional power be served"
predicate:

```text
total.power -= amount
OptimizePowerProduction()                 // re-plan producers (§3)
if total.fuel < 0:
    OptimizeCargoProduction(CARGO_FUEL, -total.fuel, false)   // §5
if total.fuel >= 0 && total.power >= 0:  return true
else:                                     // undo and fail
    total.power += amount; OptimizePowerProduction(); return false
```

---

## 3. Producer plan — `OptimizePowerProduction` (`production_manager.cpp:481-549`)

`power = -total.power` (the deficit). The fuel/power rates are
`power_generator_power = 1, power_generator_fuel = 2, power_station_power = 6, power_station_fuel = 6`
(`:482-485`). The plan is two-stage:

```text
count = (generator_power * station_fuel) / generator_fuel      # (1*6)/2 = 3

# stage 1 (:492-517)
power = -total.power
power_station_active = (power + station_power - count) / station_power   # (power+3)/6
power_station_active = min(power_station_active, power_station_count)
power -= power_station_active * 6;  if power < 0: power = 0
power_generator_active = ceil(power / 1)                        # (power+1-1)/1 = power
power_generator_active = min(power_generator_active, power_generator_count)
power -= power_generator_active * 1

# stage 2 (:519-540) — the residual: if generators cannot cover it, one more station
if power > 0:
    extra = min(ceil(power/6), power_station_count - power_station_active)
    power_station_active += extra
    power = -total.power - power_station_active * 6;  if power < 0: power = 0
    power_generator_active = min(ceil(power/1), power_generator_count)

net_production.power = power_station_active*6 + power_generator_active*1
total.power += net_production.power
total.fuel -= power_station_active*6 + power_generator_active*2
```

The `-count` bias means a station is chosen only once the deficit reaches ~3 power (below that,
generators burn less absolute fuel: 1-2 generators = 2-4 fuel vs one station's 6 fuel). Stage 2
is the part the port used to miss: it was added in `plan_power_production`
(`power/industry.rs:49-59`) with the doc note (`:9-21`).

---

## 4. Which producers are switched on/off, and in which order

`OptimizePowerConsumption` (`:551-562`) walks the complex members (the selected unit last) and
applies the plan via `UpdateUnitPowerConsumption` (`:164-186`):

```text
if order != ORDER_DISABLE:
    if order == ORDER_POWER_ON:
        if generator_active > 0:  --generator_active
        else:  ComposeIndustryMessage(unit, _(cdcc), _(b9d9), _(acbe));      # "Cannot turn X on, fuel needed." /
               UnitsManager_SetNewOrder(unit, ORDER_POWER_OFF, INIT)         #  "More fuel needed, X turned off."
    else:
        if generator_active == generator_count:
            ComposeIndustryMessage(unit, _(cfb8), _(d25b), _(07d7));         # "Cannot turn X off, other buildings need power." /
            UnitsManager_SetNewOrder(unit, ORDER_POWER_ON, INIT); --generator_active  # "More power needed, X turned on."
    --generator_count
```

`POWGEN` uses `power_generator_count/active`; every other power consumer uses
`power_station_count/active` (`UpdatePowerConsumption`, `:188-197`). Because
`OptimizePowerConsumption` consumes the planned `active` counters in **iteration order**, the
actual on/off assignment follows the complex member order; the **decision** (how many of each)
is the plan of §3.

Net effect on the order asked in the brief:

- **Turn-on priority** (to cover a deficit): **stations first**, generators fill the residual
  (§3 stage 1), then one more station and generators (§3 stage 2). A station is the cheaper
  producer (6 power for 6 fuel = 1:1) vs a generator (1 power for 2 fuel = 1:2).
- **Turn-off priority** (when the plan has to shrink back to the fuel budget): **generators
  first**, then stations. The C++ reaches this through `CheckPowerNeed` → fuel reallocation and
  a re-plan; the port encodes it explicitly in `settle_producers`
  (`power/producers.rs:155-166`, "Stations are cheaper in fuel per unit of power, so generators
  are cut first").
- **"Sources" vs "comm towers".** `POWGEN`/`POWERSTN` are the *producers* managed above;
  `COMMTWR` is a *consumer* (it consumes 1 power and 5 gold) and is shut down in the consumer
  order of §6, not by this plan.

---

## 5. Fuel reallocation — the swap priority (the core of bug 3)

When the planned producers overdraw the complex fuel, fuel mining is grown at the expense of
the other resources. `OptimizeCargoProduction(type, amount, mode)` (`:564-640`) is the single
entry used for **all three** resources (raw/fuel/gold) by the deficit loop (`:851-861`).

### 5.1 The two conversion orders in the oracle

There are **two** conversion mechanisms, and they convert in **different** orders. This is the
heart of the contradiction and is easy to misread.

**(a) `SwapProduction` — the top-level, explicit sequence (`:603-611`).**

```text
reduced_gold_mining = SwapProduction(type, CARGO_GOLD, amount)       # :603  ← gold first
amount -= reduced_gold_mining
reduced_raw_mining  = SwapProduction(type, CARGO_MATERIALS, amount)  # :607  ← raw second
amount -= reduced_raw_mining
reduced_fuel_mining = SwapProduction(type, CARGO_FUEL, amount)       # :611  ← fuel third (no-op for fuel)
```

For `type = CARGO_FUEL` this sacrifices **gold mining first**, then **raw mining**.
`SwapProduction(type_to_increase, type_to_reduce, amount)` (`:247-306`) =
`FreeUpProductionCapacity(type_to_reduce, amount)` (`:220-245`, reduces the source via
`AllocMenu_ReduceProduction`) then `AllocMenu_Optimize(complex, type_to_increase, amount,
type_to_increase)` (grows the target).

**(b) `AllocMenu_Optimize` / `Allocator::Optimize` — the low-level conversion
(`allocmenu.cpp:438-523`, `:507-509`).**

```text
alloc.Optimize(CARGO_MATERIALS, cargo, cargo_value, &raw_mining)   ||   # raw first
alloc.Optimize(CARGO_FUEL,      cargo, cargo_value, &fuel_mining)  ||   # fuel second
alloc.Optimize(CARGO_GOLD,      cargo, cargo_value, &gold_mining)        # gold third
```

This converts **raw → fuel → gold** (with the target's own flag masked out by
`cargo_material_type`). It is called both by the free-capacity step of `OptimizeCargoProduction`
(`:591-599`, gated by `free_capacity > 0 && combined_production_capacity < net_total`) and —
indirectly — by `SwapProduction` after the source has already been reduced.

So the *observable* priority of the Klei `OptimizeCargoProduction(CARGO_FUEL, …)` is:

1. **free capacity** (`AllocMenu_Optimize` only if the headroom gate `:591-592` holds — raw→fuel→gold
   inside);
2. **gold** (`SwapProduction`, `:603`);
3. **raw** (`SwapProduction`, `:607`).

The owner's brief states the opposite ("raw first, then gold"). The two lines of evidence
(`production_manager.cpp:603-611` vs `allocmenu.cpp:507-509`) are not equivalent; §8.1 asks the
Reverse Engineer to settle which one the DOS binary actually executes.

### 5.2 Rollback ("all or nothing") when `mode == false`

When the requested amount still cannot be met in `mode == false`, the partial reallocation is
rolled back and `0` is returned (`:617-633`): `AllocMenu_ReduceProduction(type, free_capacity)`
undoes the grown target, the reduced sources are restored via the inverse
`AllocMenu_Optimize(CARGO_GOLD/…/CARGO_MATERIALS/…/CARGO_FUEL, …)` calls, and `result = 0`.
`amount <= 0` returns `1` (already satisfied) (`:635-636`).

### 5.3 Where it is invoked for energy

- `CheckPowerNeed` (`:648-650`): `if total.fuel < 0: OptimizeCargoProduction(CARGO_FUEL,
  -total.fuel, false)` — before the producer plan is given up.
- The deficit loop (`:849-861`): `CheckPowerNeed(0)`, then `OptimizeCargoProduction(CARGO_MATERIALS,
  …)`, `…(CARGO_FUEL, …)`, `…(CARGO_GOLD, …)` for each still-negative balance.

---

## 6. Consumer shutdown order

Inside the deficit loop, after the mining reallocation has been tried (`:849-861`), the forced
shutdown sequence is (`:877-881`):

```text
if not resolved:
    if (!selected_unit || !ValidateIndustry(selected_unit, true))      # :877 selected/proposed factory first
    && !OptimizeAuxilaryIndustry(RESEARCH, true)                        # :878
    && !OptimizeAuxilaryIndustry(GREENHSE, true)                        # :879
    && !OptimizeAuxilaryIndustry(COMMTWR, true)                         # :880
    && !OptimizeIndustry(true)                                          # :880 constructions
    && !OptimizeMiningIndustry():                                       # :881 mine last
        return                                                          # nothing more to do
```

`OptimizeAuxilaryIndustry` (`:776-790`) shuts off an enabled `RESEARCH` → `GREENHSE` →
`COMMTWR` (`ValidateAuxilaryIndustry`, `:382-463`, sets `ORDER_POWER_OFF`).
`OptimizeIndustry` (`:713-727`) aborts a factory construction (`ValidateIndustry`, `:677-711`;
in the port this is a pause, `build_paused`). `OptimizeMiningIndustry` (`:729-774`) switches a
`MININGST` off and is the **last** resort. `UpdateLifeConsumption` (`:666-675`) turns `HABITAT`
on before the forced shutdown when workers are short (`:366-380`).

---

## 7. The "not enough energy" message

There is **no literal "not enough energy" string** in the oracle; the game renders it through
the `ComposeIndustryMessage` template with the material **"power"**.

### 7.1 Message ids and strings

| id | `en-US` | `language.json` line |
|---|---|---|
| `961d` | `Cannot turn %s on, %s needed.\n` | 300 |
| `b215` | `More %s needed, %s turned off.\n` | 292 |
| `7a37` / `f814` | `power` | 284 / 244 |
| `0aea` | `Cannot turn %s on, %s needed.\n` | 92 |
| `ff10` | `fuel` | 84 |
| `cdcc` / `b9d9` / `acbe` | `Cannot turn %s on…` / `More %s needed…` / `fuel` | 44 / 36 / 28 |
| `cfb8` / `d25b` / `07d7` | `Cannot turn %s off…` / `More %s needed…` / `power` | 68 / 60 / 52 |
| `b441` / `3226` | `Adjustments made:\n` | 76 / 308 |
| `3d58` / `61fa` / `f957` / `1dfe` / `1226` / `17c7` | mining reduced/increased to %i | 324/316/340/332/356/348 |

Emission points:

- `ValidateAuxilaryIndustry` (`:398-431`): for `production.power < 0` the material is
  `_(7a37)`/`_(f814)` ("power") (`:407-409, :423-425`), then
  `ComposeIndustryMessage(unit, _(961d), _(b215), material)` (`:431`) →
  **"Cannot turn {building} on, power needed."** (selected unit) /
  **"More power needed, {building} turned off."** (non-selected, prefixed by
  "Adjustments made:"). The same shape is used by `ValidateIndustry` (`:677-711`) and
  `OptimizeMiningIndustry` (`:765`).
- `SatisfyPowerDemand(amount)` (`:354-364`): after `OptimizePowerProduction()`, if
  `total.power < amount` it tries to power one more producer — `PowerOn(POWGEN)` first, then
  `PowerOn(POWERSTN)`. `PowerOn` (`:332-352`) emits **"Cannot turn {POWGEN/POWERSTN} on, fuel
  needed."** (`_(0aea)`, `_(ff10)`) when `Cargo_GetFuelConsumptionRate(unit_type) > total.fuel`.
  `SatisfyPowerDemand` is called from `ValidateAuxilaryIndustry` (`:436`) and `ValidateIndustry`
  (`:699`) — i.e. *when a consumer is being shut off*, the optimizer first tries to switch a
  producer on and, if that fails for lack of fuel, reports it.
- `DrawResourceMessage` (`:792-804`) appends the mining deltas (ids `3d58`/`61fa`/`f957`/`1dfe`/
  `1226`/`17c7`) to the same "Adjustments made:" buffer.

### 7.2 The build-refusal text is port-specific

The port's `BuildError::NotEnoughPower` maps to **"not enough power in the complex"**
(`production/build_rules.rs:413, :434`), and `NotEnoughFuel` to **"not enough fuel for the
power plants"** (`:435`). These are port UI strings, not oracle message ids; the oracle refuses
the build through `ValidateIndustry`/`ValidateAuxilaryIndustry` with the §7.1 templates.

---

## 8. Port status and what to change

### 8.1 Priority — **must be settled against the DOS binary first**

- Oracle top level: `SwapProduction` order is **gold → raw → fuel**
  (`production_manager.cpp:603-611`).
- Oracle low level: `Allocator::Optimize` order is **raw → fuel → gold**
  (`allocmenu.cpp:507-509`).
- Port: `optimize_masked` converts **raw → fuel → gold** (`alloc.rs:432-434`), i.e. the port
  followed the *low-level* order and collapsed the whole `OptimizeCargoProduction` +
  `SwapProduction` into one `AllocMenu_Optimize` pass (`alloc.rs:500-551`, doc comment
  `:500-519`).

Consequence: for a fuel shortfall the port sacrifices **raw before gold**, while the oracle's
`SwapProduction` sacrifices **gold before raw**. The owner's brief asserts raw-first is the
correct original behaviour — which matches the port, not the `SwapProduction` sequence.

**Do not change the order yet.** Ask the Reverse Engineer to disassemble the DOS
`OptimizeCargoProduction`/`SwapProduction` equivalent and report the actual sequence of the
`CARGO_GOLD` (`0x40`) vs `CARGO_MATERIALS` (`0x80`) reduction calls. The disassembly catalog
does not yet name these functions — the only production-manager anchor is `debugging :P` →
`fcn.00041984` = `ValidateAuxilaryIndustry` (`functions-named.csv`, `string-matches.csv:57`).
Two outcomes:

- **DOS = gold-first** (Klei `SwapProduction` faithful) → the port's `optimize_masked` conversion
  order must become gold-before-raw to reproduce it; the owner's raw-first claim is then a
  misreading.
- **DOS = raw-first** (owner correct) → the port is already right, and the Klei
  `SwapProduction` sequence is a porting artifact to ignore (the owner's brief wins).

**Resolved — see the “RE confirmation” section (after §8.3): the DOS binary is gold-first.** The
Klei `SwapProduction` order (`:603-611`) is faithful to the original; the owner's raw-first claim
describes the low-level `Allocator::Optimize` free-capacity loop (`allocmenu.cpp:507-509`), not the
observable reallocation priority. The port must be changed to sacrifice gold before raw.

### 8.2 Already correct after the previous fix (do not touch)

- The deficit loop reallocates **raw, fuel and gold** (`power/industry.rs:122-137`), not just
  fuel — the "only fuel" gap of `owner-bugs-2026-12-07.md` §1+4 is closed.
- Producer plan incl. the residual stage (`power/industry.rs:22-62`).
- Producer on/off and the generator-first fuel cut-back (`power/producers.rs:155-198`).
- Consumer shutdown order RESEARCH → GREENHSE → COMMTWR → constructions → MININGST
  (`power/totals.rs:162-166`, `power/industry.rs:166-239`).
- Shortage message composition and `Adjustments made:` prefix
  (`power/industry.rs:363-427`, `power/totals.rs:50-90`).

### 8.3 Remaining divergences to review after §8.1 is settled

1. **Priority** (§8.1, settled by the RE confirmation section): implement the swap as
   gold-first — `optimize_cargo_production` (`alloc.rs:523-551`) must sacrifice gold before raw for
   a fuel target once free capacity is exhausted (add the `SwapProduction(type, CARGO_GOLD)` step
   before `SwapProduction(type, CARGO_MATERIALS)`). `optimize_masked` (`:432-434`) keeps its
   raw→fuel→gold order.
2. **Producer re-plan cadence.** C++ `CheckPowerNeed(0)` re-plans producers on **every** loop
   iteration (`production_manager.cpp:849`); the port runs `settle_producers` once at the start
   of `optimize_complex` (`power/industry.rs:99`) and folds re-planning into its internal
   `POWER_REDISTRIBUTION_ROUNDS` loop (`power/producers.rs:107-139`). Behaviour-equivalent for
   the finite-mining-units case, but a pathological fixture could diverge — note for QA.
3. **`SatisfyPowerDemand` timing.** The oracle attempts `PowerOn(POWGEN/POWERSTN)` *when a
   consumer is shut off* (`production_manager.cpp:436, :699`); the port decides the whole
   producer plan up front in `settle_producers` and does not re-attempt per-consumer. If the DOS
   verdict or a repro shows a missed "Cannot turn X on, fuel needed." line, port
   `SatisfyPowerDemand` as a per-shutdown hook.

---

## RE confirmation — the swap priority in the DOS binary

Author: Reverse Engineer (DeepSeek v4 Pro). 2026-12-07. Source: the flat image
`origins/max-original-dasm/maxrun.flat` (base `0x10000`, the address space of
`functions-named.csv`), disassembled with Capstone 5 (x86, 32-bit). Watcom register calling
convention: EAX = `this`, EDX = arg1, EBX = arg2, ECX = arg3. The oracles were read, not modified.

### Verdict: **gold-first**

The DOS `OptimizeCargoProduction` reduces **gold (`CARGO_GOLD = 0x40`) first**, then raw
(`CARGO_MATERIALS = 0x80`), then fuel (`CARGO_FUEL = 0x20`). This is exactly the Klei
`SwapProduction` sequence (`production_manager.cpp:603-611`), **not** the owner's raw-first brief
and **not** the low-level `Allocator::Optimize` order (`allocmenu.cpp:507-509`). The port's current
raw-first conversion therefore does not reproduce the original.

### Function identification

| Function | DOS address (flat VA) | size | Identified by |
|---|---|---|---|
| `OptimizeCargoProduction` | `fcn.00040d25` | `0x252` | Called from the deficit loop of `OptimizeProduction` (`fcn.00041ea3`) with `type` = `0x80`/`0x20`/`0x40` (raw→fuel→gold at `:41fd3`/`:41ff9`/`:4201f`); body = free-capacity gate → `AllocMenu_Optimize` (`0x168e0`) → `ChangeProduction` (`fcn.00040a0a`) → three `SwapProduction` calls → rollback, matching `production_manager.cpp:564-640`. |
| `SwapProduction` | `fcn.00040b47` | `0x1de` | Guard `increase != reduce && amount > 0` (`:40b68-40b74`); two `switch`es on `0x40`/`0x80`/`0x20`; calls `FreeUpProductionCapacity` (`fcn.00040aa5`) + `AllocMenu_Optimize`, matching `:247-306`. |

Constant confirmation (dual): `enums.hpp:230-232` `CARGO_FUEL = 0x20`, `CARGO_GOLD = 0x40`,
`CARGO_MATERIALS = 0x80`; and `Cargo::Get` (`fcn.0004098c`) maps `0x40`→field 0 (gold),
`0x80`→field 2 (raw), `0x20`→field 4 (fuel).

### The three `SwapProduction` calls in `OptimizeCargoProduction`

```text
0x40e39  mov  ecx,[ebp-8]      ; amount
0x40e3c  mov  ebx,0x40         ; CARGO_GOLD        ← reduced FIRST
0x40e41  mov  edx,[ebp-0xc]    ; type (the target)
0x40e44  mov  eax,[ebp-0x10]   ; this
0x40e47  call 0x40b47          ; SwapProduction(type, CARGO_GOLD, amount) → reduced_gold_mining

0x40e55  mov  ecx,[ebp-8]      ; amount -= reduced_gold_mining
0x40e58  mov  ebx,0x80         ; CARGO_MATERIALS   ← reduced SECOND
0x40e5d  mov  edx,[ebp-0xc]
0x40e60  mov  eax,[ebp-0x10]
0x40e63  call 0x40b47          ; SwapProduction(type, CARGO_MATERIALS, amount) → reduced_raw_mining

0x40e71  mov  ecx,[ebp-8]      ; amount -= reduced_raw_mining
0x40e74  mov  ebx,0x20         ; CARGO_FUEL        ← reduced THIRD (no-op for a fuel target)
0x40e79  mov  edx,[ebp-0xc]
0x40e7c  mov  eax,[ebp-0x10]
0x40e7f  call 0x40b47          ; SwapProduction(type, CARGO_FUEL, amount) → reduced_fuel_mining
```

Raw bytes at the three sites are three `mov ebx, imm32` with the cargo constant, each immediately
before `call 0x40b47`: `bb 40 00 00 00` (`0x40e3c`), `bb 80 00 00 00` (`0x40e58`),
`bb 20 00 00 00` (`0x40e74`). The rollback block repeats the same order — `mov ecx,0x40/0x80/0x20`
and `mov edx,0x40/0x80/0x20` at `:40ee0`/`:40efd`/`:40f1a` — matching `production_manager.cpp:621-623`.

The outer deficit loop of `OptimizeProduction` (`fcn.00041ea3`) uses a **different** order —
`0x80`→`0x20`→`0x40` (raw→fuel→gold at `:41fd3`/`:41ff9`/`:4201f`). That loop only *picks which
deficient resource to grow*; it does not choose which resource to sacrifice. The sacrifice order is
the `SwapProduction` sequence above.

### Priority for the port

The original is **gold-first**: for a fuel shortfall the complex sacrifices **gold mining first,
then raw mining**. The port's `optimize_cargo_production` (`alloc.rs:523-551`) collapses the whole
`OptimizeCargoProduction` + `SwapProduction` into one `AllocMenu_Optimize` pass
(`optimize_masked`, `alloc.rs:369-442`), whose low-level conversion order is raw→fuel→gold
(`alloc.rs:432-434`, faithful to `allocmenu.cpp:507-509`). That reproduces the free-capacity path but
not the swap path.

To reproduce the original, `optimize_cargo_production` must sacrifice **gold before raw** once free
capacity is exhausted — i.e. implement the `SwapProduction(type, CARGO_GOLD)` step before
`SwapProduction(type, CARGO_MATERIALS)` (or otherwise order the reduction gold-first for a fuel
target). The low-level `optimize_masked` order (raw→fuel→gold) stays as it is; it is the free-capacity
conversion, not the sacrifice priority.

---

## Appendix A. Message-id table (production/energy subset)

| id | `en-US` | used at |
|---|---|---|
| `961d` / `b215` | `Cannot turn %s on, %s needed.\n` / `More %s needed, %s turned off.\n` | `production_manager.cpp:431` (material `power`) |
| `7a37` / `f814` | `power` | `production_manager.cpp:407-409, :423-425` |
| `0aea` / `ff10` | `Cannot turn %s on, %s needed.\n` / `fuel` | `production_manager.cpp:341` (`PowerOn`) |
| `cdcc` / `b9d9` / `acbe` | `Cannot turn %s on…` / `More %s needed…` / `fuel` | `production_manager.cpp:172` (producer off) |
| `cfb8` / `d25b` / `07d7` | `Cannot turn %s off…` / `More %s needed…` / `power` | `production_manager.cpp:178` (producer on) |
| `b441` / `3226` | `Adjustments made:\n` | `production_manager.cpp:322, :794` |
| `3d58` / `61fa` | `Raw material mining reduced/increased to %i.\n` | `production_manager.cpp:797` |
| `f957` / `1dfe` | `Fuel mining reduced/increased to %i.\n` | `production_manager.cpp:799` |
| `1226` / `17c7` | `Gold mining reduced/increased to %i.\n` | `production_manager.cpp:801` |

---

## Appendix B. Verification notes

Cross-checked first-hand: `production_manager.cpp` (full), `cargo.cpp:70-138, 183-271`,
`allocmenu.cpp:413-565`, `access.cpp:912-934`, `complex.cpp:32-147`,
`origins/max-original-dasm/01-strings.txt:13937-13979` (the same message templates and material
names exist verbatim in the DOS data object — confirming no distinct "not enough energy" string),
`functions-named.csv`/`string-matches.csv` (no `SwapProduction`/`OptimizeCargoProduction` anchor
yet). Port: `power.rs`, `power/industry.rs`, `power/producers.rs`, `power/totals.rs`,
`alloc.rs`, `production/build_rules.rs`. Terminology per the glossary (`raw`/`fuel`/`gold`/
`power`/`workers`, complex = the pooled `Complex`). The oracles were not modified.
