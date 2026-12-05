# Simulation invariant catalog — minimal core (economy + combat)

Version 0.3 · 2026-12-04 · Analyst (catalog), Developer (implementation status)

The minimal core of checkable properties guaranteed by the **Klei Oracle**
(`origins/max-cpp-port/`). The properties are formulated not from the defects found but
from the oracle code: every line is a concrete branch/formula that the oracle
guarantees unconditionally. The `file:line` reference points to the line where
the guarantee is anchored.

The selection rule (see `test-organization.md`, A5): **no property — no test**;
every line of the catalog must be checkable by a property/unit/integration test
with a clear failure message. Notes without a checkable invariant do not belong
here.

The names in the table are the oracle identifiers (`ORDER_BUILD`, `MININGST`,
`SUBMARNE`, etc.); the DSL correspondences are kept in `domain-map.md` (Analyst
rule 1).

## Catalog (15 properties)

| # | Subsystem | Property (what must hold; otherwise — a test failure) | Oracle (file:line) | Test |
|---|---|---|---|---|
| E1 | Economy / production | A factory (`SHIPYARD/LIGHTPLT/LANDPLT/TRAINHAL/AIRPLT`) consumes `raw` **only** when the order is `ORDER_BUILD` and the state ≠ `ORDER_STATE_UNIT_READY`; under `ORDER_POWER_OFF`, `ORDER_HALT_BUILDING`, `ORDER_DISABLE` or `UNIT_READY` the consumption is 0. Failure: «factory in state <state> consumed <N> raw». | `origins/max-cpp-port/src/cargo.cpp:88-95` | property |
| E2 | Economy / consumption | Buildings `COMMTWR/POWERSTN/POWGEN/HABITAT/RESEARCH/GREENHSE` consume resources (fuel/power/life/gold) **only** under `ORDER_POWER_ON`; under any other order — zero consumption. Failure: «building <type> consumed resources in order <order>». | `origins/max-cpp-port/src/cargo.cpp:99-105` | property |
| E3 | Economy / mining | `MININGST` accrues output only under `ORDER_POWER_ON` or `ORDER_NEW_ALLOCATE`, and `gold/raw/fuel = (mining_rate × difficulty) / 4`, `difficulty ∈ {4,5,6}` (5 — Master, 6 — God for the computer). Failure: «mining output <got> ≠ rate×difficulty/4 <expected>». | `origins/max-cpp-port/src/cargo.cpp:106-124` | property |
| E4 | Economy / mining | The free capacity of a single station `free_capacity = 16 − total_mining`: the total output of the station per turn does not exceed 16. Failure: «mine total_mining <N> exceeds cap 16». | `origins/max-cpp-port/src/cargo.cpp:122`, `allocmenu.cpp:485-500` | property ×2 (formula + cap) |
| E5 | Economy / complex | The resources of a complex are aggregated strictly by membership: a unit adds `inventory + net_production` only to **its own** complex (`GetComplex() == complex`); units of another complex do not affect the balance. Failure: «complex balance polluted by unit of another complex». | `origins/max-cpp-port/src/access.cpp:912-934` | property/integration |
| E6 | Economy / energy | A generator (`POWGEN/POWERSTN`) does not switch on if the fuel reserve is below its consumption rate (`Cargo_GetFuelConsumptionRate > total.fuel`); the rates: `POWGEN=2`, `POWERSTN=6`. Failure: «power plant <type> powered on without fuel reserve». | `origins/max-cpp-port/src/production_manager.cpp:332-352`, `cargo.cpp:183-197` | property (reserve boundaries) |
| E7 | Economy / balance | After `ProductionManager_OptimizeProduction` (a non-remote command) the complex balance is non-negative: the optimisation loop terminates only when `total.{raw,fuel,gold,power,life} ≥ 0`, or having exhausted all switch-offs (early exit). Failure: «complex deficit <field>=<N> after optimization». | `origins/max-cpp-port/src/production_manager.cpp:830-901` | property/integration (balance boundaries) |
| C1 | Combat / reaction (sentry) | A reaction (including `ORDER_SENTRY`) triggers only with `shots > 0`, a target within `ATTRIB_RANGE` (`Access_IsWithinAttackRange`), a valid target (`Access_IsValidAttackTarget`) and `ShouldAttack`. Out of range or without shots — no reaction. Failure: «unit reacted out of range / with 0 shots». | `origins/max-cpp-port/src/units_manager.cpp:4709-4735` | property + unit |
| C2 | Combat / visibility | A reaction/attack requires visibility of the target: `ShouldAttack` returns false if `!target->IsVisibleToTeam(attacker->team)`. An invisible target does not provoke a reaction. Failure: «unit reacted to an invisible target». | `origins/max-cpp-port/src/units_manager.cpp:4643-4644` | property + unit |
| C3 | Combat / stealth | A submarine (`SUBMARNE`, always underwater) is invisible to an ordinary scan: without sea stealth coverage (`GetStealthSea == 0`, provided only by `CORVETTE`) `DrawStealth` does not reveal it to the team; the target class is `TARGET_CLASS_SEA_STEALTH` until it is spotted. Failure: «submarine revealed by ordinary scan». | `origins/max-cpp-port/src/unitinfo.cpp:2872-2884`, `access.cpp:609-621`, `units_manager.cpp:1994-1998` | property ×2 + unit |
| C4 | Combat / ammunition | Every shot spends ammunition: `PrepareFire` decrements `ammo` (always) and `shots` (in turn-based mode). After a shot `shots` is monotonically non-increasing. Failure: «shots/ammo not decremented on fire». | `origins/max-cpp-port/src/unitinfo.cpp:4805,4813` | unit |
| C5 | Combat / movement | An air unit spends `speed` for every step of the path: `Paths_TakeStep` performs `unit->speed -= cost` (and recomputes `shots` for non-`MOVE_AND_FIRE`); `GameManager_RealTime` makes the step free, `group_speed` is not below 1. Failure: «air unit moved without spending speed». | `origins/max-cpp-port/src/airpath.cpp:458-484` | unit |
| C6 | Combat / damage | The attack damage `damage = max(1, effective_attack − armor)`, where `effective_attack = ((5 − attack_potential) × attack) / 4` at `attack_potential > 1`, otherwise `attack`; against `SUBMARNE` from `BOMBER`/`ALNPLANE` — `effective_attack /= 2`. Armor never makes the damage zero. Failure: «damage <1 or != max(1, effective_attack−armor)». | `origins/max-cpp-port/src/units_manager.cpp:4958-4985` | property |
| C7 | Combat / destruction | `AttackUnit` clamps the damage against `hits` (`hits = max(0, hits − damage)`), `hits` never goes negative; at `hits == 0` the unit switches to `ORDER_EXPLODE`. The oracle also sets `ORDER_EXPLODE` for any damaged unit outside `EXPLODE`/`DESTROY`; the test checks only the zero case. Failure: «hits negative / destroyed unit not in ORDER_EXPLODE». | `origins/max-cpp-port/src/unitinfo.cpp:1566-1570,1614-1616` | unit |
| C8 | Combat / speed per shot | In turn-based mode a shot of a unit without `MOVE_AND_FIRE` deducts a share of `ATTRIB_SPEED`: at `S = ATTRIB_SPEED`, `R = ATTRIB_ROUNDS` and `shots` **after** the decrement `speed -= floor((shots+1)·S/R) − floor(shots·S/R)`, saturating at 0. After every shot `speed = floor(shots·S/R)`, and over the whole volley exactly `S` is deducted. In real time and for `MOVE_AND_FIRE` units there is no deduction; `group_speed` does not change. Failure: «shot did not spend its speed share / speed != floor(shots*S/R)». | `origins/max-cpp-port/src/unitinfo.cpp:4195-4211,4807-4817` | unit + integration |

## Implementation status

All 15 invariants are implemented. The property tests generate states and
boundary values (a deterministic LCG + full order/state tables); the unit tests
live in `#[cfg(test)]` next to the private functions. Negative check: 17
temporary mutations of the production code (one per checked branch) — every
corresponding test failed; the production code was restored. The invariants
revealed no real defects: `cargo nextest run -p max_core --no-default-features` —
940/940 passed.

| # | Status | Test (file::name) |
|---|---|---|
| E1 | implemented | `game-client/crates/max_core/tests/invariants_economy_property.rs::e1_factory_raw_consumption_requires_build_and_not_unit_ready` |
| E2 | implemented | `game-client/crates/max_core/tests/invariants_economy_property.rs::e2_power_buildings_consume_only_when_powered_on` |
| E3 | implemented | `game-client/crates/max_core/tests/invariants_economy_property.rs::e3_mining_output_follows_order_and_difficulty` |
| E4 | implemented | `.../invariants_economy_property.rs::e4_free_capacity_is_sixteen_minus_total_mining`; `.../e4_allocation_saturates_at_sixteen` |
| E5 | implemented | `.../invariants_economy_property.rs::e5_complex_balance_is_isolated_by_complex_membership` |
| E6 | implemented | `.../invariants_economy_property.rs::e6_power_plant_requires_its_fuel_reserve` |
| E7 | implemented | `.../invariants_economy_property.rs::e7_optimization_leaves_no_negative_balance` |
| C1 | implemented | `.../invariants_combat_property.rs::c1_reaction_requires_shots_range_and_a_valid_target`; `game-client/crates/max_core/src/combat.rs::tests::invariant_c1_reaction_needs_shots_and_range` |
| C2 | implemented | `.../invariants_combat_property.rs::c2_invisible_target_does_not_trigger_reaction`; `game-client/crates/max_core/src/combat.rs::tests::invariant_c2_reaction_needs_target_visibility` |
| C3 | implemented | `.../invariants_combat_property.rs::c3_submarine_is_hidden_from_an_ordinary_scan`; `.../c3_corvette_sea_stealth_reveals_the_submarine`; `game-client/crates/max_core/src/access.rs::tests::invariant_c3_submarine_target_class_is_sea_stealth_until_spotted` |
| C4 | implemented | `game-client/crates/max_core/src/combat.rs::tests::invariant_c4_prepare_fire_spends_ammo_and_shots` |
| C5 | implemented | `game-client/crates/max_core/src/unit_order.rs::tests::invariant_c5_air_step_spends_speed` |
| C6 | implemented | `.../invariants_combat_property.rs::c6_damage_is_never_below_one` |
| C7 | implemented | `game-client/crates/max_core/src/combat.rs::tests::invariant_c7_hits_never_go_negative_and_zero_explodes` |
| C8 | implemented | `game-client/crates/max_core/src/combat.rs::tests::a_shot_spends_a_share_of_speed_outside_move_and_fire`; `game-client/crates/max_core/tests/turn_based_combat.rs::a_turn_based_volley_spends_the_whole_speed_budget` |

## Why these 15 were chosen first

1. **Coverage of both critical axes.** Economy (E1–E7) and combat (C1–C7) are two
   subsystems where a regression breaks the game balance entirely; the other
   subsystems (paths, interface, network) depend on these two and are covered
   later.

2. **Every row is an unconditional guarantee of the oracle, not an observation.**
   The properties are formulated from concrete branches (`if`/a formula), not from
   a «found defect»: a regression in the port yields a deterministically failing
   test with an exact message, not a «roughly similar» behaviour.

3. **Minimal coupling → maximal value.** E1–E4 and C1, C4, C6 are pure functions
   (`Cargo_GetNetProduction`, `UnitsManager_CheckReaction`,
   `UnitsManager_GetAttackDamage`, `PrepareFire`); their invariants are checked by
   property tests on generated states and boundaries, and C1/C2/C3, C4, C5, C7 —
   also by unit tests at the private functions. E5, E7 and C2, C3 are integration
   by nature: they catch composition errors (aggregation by complex, the balance
   after optimisation, the stealth maps).

4. **The examples listed in the task are closed explicitly.** «A switched-off/paused
   factory» → E1; «a station from the reserve» → E6; «output by order» → E3;
   «allocation by complex» → E5; «deduction by ORDER_BUILD, not UNIT_READY» → E1;
   «sentry in range+scan» → C1; «the submarine is invisible to an ordinary scan» →
   C3; «shots per shot» → C4; «speed per shot» → C8; «air spends speed» → C5;
   «a reaction requires visibility» → C2.

5. **The invariants are closed and do not overlap.** Every test checks exactly one
   property with one failure reason; there are no duplicating pairs that would
   fail «in company» on a regression and blur the diagnostics.

## Core boundaries (what is deliberately NOT included)

- Paths/route search, save/load determinism, golden/CRC, network — separate axes,
  not part of the minimal core of economy and combat.
- The exact rate tables (`Cargo_GetRawConsumptionRate` by unit type) are data
  (golden tables), not an invariant; only the guarantee formulas themselves (E3)
  and the thresholds (E4, E6) are fixed here.
- AI strategies and the order of squad processing are not a deterministic
  invariant, a separate task for the reverse engineer.

## Coverage of manual defects (November 2026)

The 4 defects of the manual run — distribution by layer:
- **Submarines (stealth)** → C3 (in the catalog), property c3_submarine_is_hidden_from_an_ordinary_scan.
- **Infinite shots** → C4 (in the catalog), unit invariant_c4_prepare_fire_spends_ammo_and_shots.
- **The AWAC/scanner radar (animation)** → PRESENTATION, not a simulation invariant;
  covered by the frame tests spinning_turret_animation.rs + golden, outside this catalog.
- **The stats of a visible enemy** → PRESENTATION/UI, covered by enemy_unit_panel.rs, outside the catalog.
