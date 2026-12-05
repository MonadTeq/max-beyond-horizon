# `upgrade_vectors` — reference research/upgrade costs

Vector generator for P6 (`docs/development/PLAN-production.md`). It
re-runs the **float formulas of the C++ port** (`std::pow(..., 7.5)`) and
prints the exact values the Rust simulation must reproduce **without `f64`**
(DESIGN §6.4: `#![deny(clippy::float_arithmetic)]`).

The oracle (unchanged):

| File | What is taken |
|---|---|
| `origins/max-cpp-port/src/upgradecontrol.cpp` | `UpgradeControl_CalculateCost` (`upgradecontrol.cpp:214`), `UpgradeControl_Factors` (`:29`), the `UpgradeControl::Init` step (`:113`) |
| `origins/max-cpp-port/src/researchmenu.cpp` | `ResearchMenu_UpdateResearchProgress` (`:109`), `ResearchMenu_ApplyUpgrades` (`:137/196`), `ResearchMenu_CalculateFactor` (`:258`) |
| `origins/max-cpp-port/src/teamunits.cpp` | `TeamUnits_UpgradeOffsetFactor` (`:271`), `TeamUnits_GetUpgradeCost` (`:189`) |
| `origins/max-cpp-port/src/settings.cpp` | the `*_factor` defaults (`:70-77`: 16/16/8/32/32/16/8/8) |

## Run

```sh
docker run --rm -v "D:/dev/max-port-debug:/src" \
    -w /src/game-client/tools/upgrade_vectors max-port-build:latest \
    bash -c 'g++ -O2 -std=c++17 main.cpp -o /tmp/upgrade_vectors && \
             /tmp/upgrade_vectors > /src/game-client/tools/upgrade_vectors/vectors.txt'
```

`vectors.txt` is committed; the test copy is
`game-client/crates/max_core/tests/data/upgrade_vectors.txt` (2.8 MB, 135 452
lines). Tests: `game-client/crates/max_core/tests/research.rs`.

## Format

| Line | Fields | Meaning |
|---|---|---|
| `turns_default` | `topic level turns` | research turns for the topic's default factor |
| `research` | `factor level turns` | the same turns for an arbitrary `factor` (1/2/4/8/16/32/64/128) |
| `factor` | `base_value level factor` | `ResearchMenu_CalculateFactor` = `base*level/10` |
| `apply` | `topic base_value level old new` | `ResearchMenu_ApplyUpgrades` deltas (for COST — the `(level+9)/2` formula, clamping hits/speed to `u16`) |
| `offset` | `value offset` | `TeamUnits_UpgradeOffsetFactor` (1/2/5/10) |
| `cost` | `id current factor base cost` | `UpgradeControl_CalculateCost` |
| `cost_team` | `id base current factor step cost` | `TeamUnits_GetUpgradeCost`: level difference, minimum 1 |

`id` — `ATTRIB_*` (0 attack, 1 rounds, 2 range, 3 armor, 4 hits, 5 speed,
6 scan, 7 turns, 8 ammo). For `cost`/`cost_team` the generator skips inputs
where C++ gets NaN/Inf (`current - factor <= 0` for non-turns); the
`(int32_t)double` overflow is printed as `-2147483648` — the x86 `cvttsd2si`
behavior, which Rust repeats too (`i32::MIN`).

## Integer formula (Rust)

`max_core::research` computes `(p/q)^7.5` in Q48:

```
(p/q)^7.5 = p^7 * sqrt(p*q) / q^8
v = 2^48; 7 × v = v*p/q;      // x^7 in Q48
root = isqrt(p * 2^96 / q);   // sqrt(x) in Q48
value = (v * root) / 2^48;    // x^7.5 in Q48
cost = value * factor / 2^48;
```

The result is cross-checked against the `std::pow` vectors bit-for-bit:
58 086 costs, 656 research turns, 61 000+ deltas — 0 mismatches.
