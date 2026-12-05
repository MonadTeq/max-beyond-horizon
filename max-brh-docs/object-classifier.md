# System classifier of game objects

The canonical taxonomy of game objects (DSL). Maintained by the Analyst;
consistent with `domain-map.md` (the "domain term → Rust name → C++
identifier" table).

## Key criteria (data-driven)

- **Combat/non-combat** — the **`attack`** attribute (`ATTRIB_ATTACK`):
  `attack > 0` — combat; `attack = 0` — non-combat (the `BASE_UNIT_VALUES`
  table, C++ `SC_ATTRI`).
- **Mobile/stationary** — the **`STATIONARY` (0x200)** flag: set — immobile
  (`speed = 0`), cleared — mobile (`speed > 0`). The `speed` attribute is a
  consequence, not the marker.
- **Building/other-stationary** — the **`BUILDING` (0x10)** flag = "a 2×2
  structure": `Building = STATIONARY ∧ BUILDING`;
  `Stationary = STATIONARY ∧ ¬BUILDING` (`BUILDING ⟹ STATIONARY`). Semantic
  exception (owner decision): turrets (`GUNTURRT`/`ARTYTRRT`/`ANTIAIR`/
  `ANTIMSSL`) are **buildings** semantically, although by flags they are 1×1
  `STATIONARY` without `BUILDING`; mines are **stationary units** (not
  buildings).
- **Mobile environment** — the `MOBILE_AIR_UNIT` (0x40) / `MOBILE_SEA_UNIT`
  (0x80) / `MOBILE_LAND_UNIT` (0x100) flags. **`HOVERING` (0x10000) is not an
  environment** but a runtime flight state of air units (`UnitInfo::Take`/
  `Land`); it does not occur in `SC_UNITS`.

Attributes — from `BASE_UNIT_VALUES` (C++ `SC_ATTRI`); flags — from `SC_UNITS`
(`UNIT_TYPE_PROPERTIES`, `access.rs`).

## Units

```
Unit
├── Combat — attack > 0
│   ├── Combat building (stationary guns)
│   │   └── GUNTURRT (gun), ARTYTRRT (artillery), ANTIAIR (anti-air), ANTIMSSL (missile launcher)
│   ├── Combat stationary (mines — immobile units)
│   │   └── LANDMINE (land), SEAMINE (sea)
│   └── Combat mobile
│       ├── Ground: TANK, ARTILLRY, ROCKTLCH, MISSLLCH, SP_FLAK
│       ├── Amphibious (ground-sea): SCOUT
│       ├── Air: FIGHTER, BOMBER
│       ├── Sea: CORVETTE, FASTBOAT, BATTLSHP, SUBMARNE, MSSLBOAT
│       ├── Infantry: INFANTRY, COMMANDO
│       └── Alien (combat): JUGGRNT (sea), ALNTANK/ALNASGUN (ground), ALNPLANE (air)
└── Non-combat — attack = 0
    ├── Non-combat building
    │   ├── Producing (unit plants): TRAINHAL, LIGHTPLT, LANDPLT, AIRPLT, SHIPYARD
    │   ├── Producing resources/workers: POWERSTN, POWGEN, COMMTWR, HABITAT,
    │   │                                GREENHSE, RESEARCH, MININGST
    │   ├── Non-producing: RADAR, ADUMP, FDUMP, GOLDSM, DEPOT, HANGAR,
    │   │                   DOCK, BARRACKS, LANDPAD, WTRPLTFM,
    │   │                   ROAD, BRIDGE, BLOCK
    │   └── Connector (complex infrastructure): CNCT_4W
    ├── Alien derelict (Interplay leftovers, not buildable by the player)
    │   └── SHIELDGN (Monopole Mine), SUPRTPLT (Support Plant), RECCENTR (Recreation Center)
    └── Non-combat mobile
        ├── Builder: CONSTRCT, ENGINEER (amphibious), BULLDOZR, MINELAYR (ground), SEAMNLYR (sea)
        ├── Reconnaissance/observation: SURVEYOR (amphibious), SCANNER (ground), AWAC (air)
        ├── Supply (ground): SPLYTRCK, FUELTRCK, GOLDTRCK, REPAIR
        └── Transport: AIRTRANS (air), CLNTRANS (amphibious), SEATRANS, CARGOSHP (sea)
```

### Unit classification axes

The classification is carried by `enum` (the single source of truth); behavior —
by behavioral traits (owner decision, variant C).

| Axis | Values | Rust (enum) | C++ |
|---|---|---|---|
| Combat role | Combat / Non-combat | `CombatRole::{Combat, NonCombat}` | `attack > 0` / `attack = 0` |
| Form | Building / Mobile / Other-stationary | `Mobility::{Building, Mobile, Stationary}` | `BUILDING(0x10)`† / `¬STATIONARY` / `STATIONARY(0x200)∧¬BUILDING` |
| Footprint (map size) | 1×1 / 2×2 | `Footprint::{Single, Quad}` | `BUILDING(0x10)` |
| Mobile environment | Air / Amphibious / Ground / Sea | `Environment::{Air, Amphibious, Ground, Sea}` | `MOBILE_AIR_UNIT` / `SEA\|LAND` / `MOBILE_LAND_UNIT` / `MOBILE_SEA_UNIT` |
| Producing | Producing / Non-producing | `is_producing()` | `Cargo_GetNetProduction` (12 types) |
| Cargo (type) | None / Resource / Unit | `CargoKind::{None, Resource, Unit}` | `cargo_type` (`CARGO_TYPE_*`) |

† Turrets are semantically buildings (`Mobility::Building`) but
`Footprint::Single` (the `BUILDING` flag is not set). Invariant:
`Footprint::Quad ⟹ Mobility::Building` (the converse is false). `Footprint` is
layout, `Mobility::Building` is semantics.

Stable `Footprint` serialization tags (do not rely on the variant order):
`Single = 0`, `Quad = 1`.

## Producing units

A producing unit is a unit with **consumption** and **production** (resources,
workers, units, credits). There is no separate "power" axis: power is one of
the consumption kinds. Source — `Cargo_GetNetProduction` (exactly 12 types):
5 unit plants + 6 resource buildings + the mine. Properties of a producing
unit:

- **Consumption** — what it needs to operate: power, raw, fuel, gold, workers.
- **Production** — what it yields: raw, fuel, gold, workers, units, credits.
- **Modes** (several):
  1. **Power On/Off** — the basic mode (on/off);
  2. **Mine allocation** — redistributing the mined output (raw/fuel/gold)
     into the complex;
  3. **Plant speed** — a multiplier: faster production at the cost of higher
     raw consumption per turn.

Examples:

| Unit | Consumes | Produces |
|---|---|---|
| Mine (`MININGST`) | power | raw / fuel / gold (per allocation) |
| Gold Refinery (`COMMTWR`) | power + gold ore | refined gold (credits) |
| Habitat (`HABITAT`) | — (no power) | 3 workers |
| Eco-Sphere (`GREENHSE`) | 1 worker + 1 power | 1 colonist/turn |

Detailed properties per unit — [`unit-properties.md`](unit-properties.md).

## Non-units

```
Non-unit
├── Effect
│   ├── Projectile: ROCKET, TORPEDO, ALNMISSL, ALNTBALL, ALNABALL
│   ├── Explosion: LNDEXPLD, AIREXPLD, SEAEXPLD, BLDEXPLD, HITEXPLD
│   ├── Rubble: LRGRUBLE, SMLRUBLE
│   └── Trail: RKTSMOKE, TRPBUBLE
├── Decoration/construction site (Decoration): LRGTAPE, SMLTAPE, LRGSLAB, SMLSLAB, LRGCONES, SMLCONES
└── Story decoration (removed/hidden): MASTER, HARVSTER, WALDO
```

## Notes

- **`HOVERING` (0x10000) is a runtime state, not a type class.** Absent from
  `SC_UNITS`; set by `UnitInfo::Take()` and cleared by `UnitInfo::Land()` only
  for air units (`MOBILE_AIR_UNIT`). Not used for classification.
- **Amphibious units** (`MOBILE_SEA_UNIT | MOBILE_LAND_UNIT`): `SCOUT`,
  `CONSTRCT`, `ENGINEER`, `SURVEYOR`, `CLNTRANS` — they move on land and water
  (`land_type = LAND|WATER|COAST`).
- **`BUILDING` (0x10) = a 2×2 structure**, not "any building": turrets, mines,
  `POWGEN`, `RADAR`, storages, the connector are 1×1 `STATIONARY` without
  `BUILDING`. Semantically turrets are buildings, mines are stationary units
  (owner decision).
- **Cargo has a type, and it is exclusive:** determined by `cargo_type`
  (`RAW`/`FUEL`/`GOLD` — resource; `LAND`/`SEA`/`AIR` — unit), not just by
  `storage`. Both kinds never occur on one carrier.
- **Mine layers** (`MINELAYR`, `SEAMNLYR`) are builders by nature: they build
  mines from the material in their hold (resource cargo).
- **`BARRACKS` and `SUPRTPLT` are not producing** (`Cargo_GetNetProduction`
  does not contain them): `BARRACKS` — infantry repair/upgrade, `SUPRTPLT` —
  an alien building.
- Effects and decorations logically do not belong to the unit classifier
  (mixing them is a layer violation). Their current coexistence with
  `UnitType` (93 types) is technical debt, removed per programmer rule 2.
- Story decorations (`MASTER`, `HARVSTER`, `WALDO`) are not part of the game
  classifier; they are recorded as special objects of story missions.
- The concrete "type → class/axis" mapping is maintained in `domain-map.md`.
