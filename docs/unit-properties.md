# Unit properties (producing)

A detailed description of producing-unit properties: consumption, production
and modes. Maintained by the Analyst; data — from the oracles (Klei Oracle:
`cargo.cpp`, `Cargo_GetNetProduction`, `Cargo_ApplyUnitConsumption`, the
`Cargo_Get*Rate` rates; cross-checked with the Interplay Oracle).

## The producing unit model

A producing unit has:

- **Consumption** — what it needs to operate (power, raw, fuel, gold,
  workers);
- **Production** — what it yields (raw, fuel, gold, workers, units, credits);
- **Modes** — how it operates:
  1. **Power On/Off** — the basic mode (on/off);
  2. **Mine allocation** — redistributing the mined output (raw/fuel/gold)
     into the complex;
  3. **Plant speed** — a multiplier: faster production at the cost of higher
     raw consumption per turn.

## Consumption rates (C++ `cargo.cpp`)

### Power — `Cargo_GetPowerConsumptionRate`

| Unit | Rate |
|---|---|
| `SHIPYARD`, `LANDPLT`, `AIRPLT`, `LIGHTPLT`, `TRAINHAL`, `GREENHSE`, `RESEARCH`, `COMMTWR`, `MININGST` | +1 (consumer) |
| `POWERSTN` | −6 (producer) |
| `POWGEN` | −1 (producer) |
| others | 0 |

### Fuel — `Cargo_GetFuelConsumptionRate`

| Unit | Rate |
|---|---|
| `POWERSTN` | 6 |
| `POWGEN` | 2 |
| others | 0 |

### Workers — `Cargo_GetLifeConsumptionRate`

| Unit | Rate |
|---|---|
| `HABITAT` | −3 (produces 3 workers) |
| `TRAINHAL`, `GREENHSE`, `RESEARCH` | +1 (consumes 1 worker) |
| others | 0 |

### Gold — `Cargo_GetGoldConsumptionRate`

| Unit | Rate |
|---|---|
| `COMMTWR` | 5 (consumes gold ore) |
| others | 0 |

### Raw — `Cargo_GetRawConsumptionRate` (× the speed multiplier)

| Unit | Rate |
|---|---|
| `TRAINHAL` | 1 × multiplier |
| `ENGINEER`, `CONSTRCT` | 2 × multiplier |
| `SHIPYARD`, `LANDPLT`, `AIRPLT`, `LIGHTPLT` | 3 × multiplier |
| others | 0 |

The speed multiplier: 1 → 1, 2 → 4, 4 → 12.

## Producing unit summary

| Unit | Consumes | Produces | Modes |
|---|---|---|---|
| `POWERSTN` (Power Station) | 6 fuel | 6 power | Power On/Off |
| `POWGEN` (Power Generator) | 2 fuel | 1 power | Power On/Off |
| `MININGST` (Mining Station) | 1 power | raw / fuel / gold (per allocation) | Power On/Off + Allocate |
| `COMMTWR` (Gold Refinery) | 1 power + 5 gold ore | refined gold (credits) | Power On/Off |
| `HABITAT` (Habitat) | — | 3 workers | Power On/Off |
| `GREENHSE` (Greenhouse) | 1 power + 1 worker | 1 colonist/turn | Power On/Off |
| `RESEARCH` (Research Center) | 1 power + 1 worker | research | Power On/Off |
| `TRAINHAL` (Training Hall) | 1 power + raw (1×) | units (infantry) | Power On/Off + Speed |
| `SHIPYARD`/`LANDPLT`/`AIRPLT`/`LIGHTPLT` | 1 power + raw (3×) | units | Power On/Off + Speed |
| `BARRACKS`/`SUPRTPLT` | raw (a separate path, no power in the rates) | units | Power On/Off |

## Notes

- Mine allocation (`MININGST`) — redistributing the output between raw, fuel
  and gold; the total is capped (`raw + fuel + gold ≤ 16`).
- Plant speed — a production multiplier: more raw per turn → a faster unit
  build (the raw rate is multiplied by 1/4/12).
- **Manual ↔ C++ discrepancy:** the manual states "8 fuel" for the Power
  Station; the C++ oracle (`Cargo_GetFuelConsumptionRate`) — **6 fuel → 6
  power**, and this is correct (the generator — 2 fuel → 1 power; hence the
  Power Station's advantage). The oracle's value (6) is accepted.
- Exact values per unit and the relation to the complex — in `domain-map.md`
  and `architecture/client/game-mechanics.md`.
