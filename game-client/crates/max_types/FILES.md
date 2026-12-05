# max_types — module map

> Convention: [`conventions.md` §2.7](../../../docs/conventions.md). Every
> non-test module under `src/` is listed below with its path, module path and
> one line of purpose; the test modules are listed separately. A new module or
> a change of a module's responsibility updates this file in the same commit.

A module that was split under HR-2.2 keeps its public path: the parent module
declares the child modules and re-exports the moved public items, so
`crate::<module>::<item>` did not change. The source of truth for the split
policy is [`hard-requirements.md` §2 and §8](../../../docs/development/hard-requirements.md).

`src/lib.rs` is the library root (`crate` for the `max_types` library).

## Modules

| File | Module | Purpose |
|---|---|---|
| `src/enums/constants.rs` | `crate::enums::constants` | Unit flags, cargo, connector, AI-state and info-map bit masks. |
| `src/enums/surface.rs` | `crate::enums::surface` | `Surface` — the cell passability bit mask (`SURFACE_TYPE_*`). |
| `src/enums/teams.rs` | `crate::enums::teams` | Team, clan, difficulty, mode, planet, research and match-state enums. |
| `src/enums/unit_orders.rs` | `crate::enums::unit_orders` | Unit order and order-state enums (`UnitOrderType`, `UnitOrderStateType`). |
| `src/enums/unit_type.rs` | `crate::enums::unit_type` | `UnitType` — the 93 `ResourceID` variants and their resource tokens. |
| `src/enums.rs` | `crate::enums` | All C++ enumerations and bit masks with exact `#[repr]`, discriminants and conversions. |
| `src/events.rs` | `crate::events` | DTOs of the authoritative team state (packet 54). |
| `src/geo.rs` | `crate::geo` | `Point`, `PathStep`, `Direction`, `DIRECTION_OFFSETS` and the map dimensions. |
| `src/input.rs` | `crate::input` | Protocol DTOs of incoming packets (`Command` and its payloads). |
| `src/lib.rs` | `crate` | `max_types` — the shared domain and protocol types of the port. |
| `src/map.rs` | `crate::map` | `SurfaceMap`, `ResourceMapEntry`, `ResourceMap` and `Map`. |
| `src/team.rs` | `crate::team` | Leaf team types: `TeamId`, `TeamKind`, `Team`, `ResearchTopicInfo`, `Complex`, `Cargo`. |
| `src/unit.rs` | `crate::unit` | `UnitId` (16-bit id with the team in the high bits) and `UnitListKind`. |
| `src/universe.rs` | `crate::universe` | Facade transport DTOs `NetworkCommand`/`RemoteCommand` (stage B). |
| `src/victory.rs` | `crate::victory` | `MissionCategory` — a pure enumeration of the C++ mission categories. |

## Tests

Unit tests live in `src/` next to the code and are included with
`#[cfg(test)] #[path = "<name>_tests.rs"] mod tests;` — the `*_tests.rs` files
do not count toward HR-2.2 and get no row above:

`src/enums_tests.rs`, `src/geo_tests.rs`, `src/input_tests.rs`,
`src/map_tests.rs`, `src/unit_tests.rs`.
