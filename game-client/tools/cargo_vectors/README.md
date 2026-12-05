# `cargo_vectors` — C++ reference vectors of the mobilization screen (`CargoMenu`)

Reference-value generator for P7: **not Rust**, but a re-run of the C++ port's
formulas and conditions. It prints the lists, prices and upgrade costs that the
Rust client must reproduce bit-for-bit.

## The oracle (unchanged)

| File | What is taken |
|---|---|
| `origins/max-cpp-port/src/cargo.cpp` | `Cargo_GetRawConsumptionRate` (`:140`) — rate 1/2/3 |
| `origins/max-cpp-port/src/cargomenu.cpp` | `CargoMenu::unit_types1` (`:176`), `BuyUnit` (`:546`) — `3 · ATTRIB_TURNS` |
| `origins/max-cpp-port/src/purchasetypeselector.cpp` | list-row price (`:40`): `STATIONARY` → `CONSTRCT`, `COMMANDO`/`INFANTRY` → `TRAINHAL`, otherwise `LANDPLT` |
| `origins/max-cpp-port/src/abstractupgrademenu.cpp` | `IsBuildable` (`:681`), `IsUnitFiltered` (`:699`), `IsBetterUnit` (`:727`), `AddUpgradeMilitary/Generic/Mobile` (`:224/296/320`) |
| `origins/max-cpp-port/src/upgradecontrol.cpp` | `Init` (step 1/2/5/10, `:102`), `CalculateCost` (`:58`), `UpgradeControl_CalculateCost` (`:214`, `std::pow`) |
| `assets/PATCHES.RES` | `SC_UNITS` (flags, `Units::LoadResource`), `SC_ATTRI` (base attributes) |
| `default.game_rules.lua` | `max_builder_capability_list` — which builder builds what (the same table as `max_core::production::BUILDABLE`) |

## Data

`data.inc` — a C++ fragment with the 93 types (flags + turns/hits/armor/attack/
speed/range/rounds/scan/storage/ammo) and the «builder → unit» table. Generated
from `assets/PATCHES.RES` (XOR key `ResourceManager_GenericTable`):

```sh
python game-client/tools/gen_cargo_data.py
```

## Run

```sh
docker run --rm -v "D:/dev/max-port-debug:/src" \
    -w /src/game-client/tools/cargo_vectors max-port-build:latest \
    bash -c 'g++ -O2 -std=c++17 main.cpp -o /tmp/cargo_vectors && \
             /tmp/cargo_vectors > /src/game-client/tools/cargo_vectors/vectors.txt'
```

`vectors.txt` is committed; `max_app/tests/cargo_vectors.rs` reads it directly.

## Format

| Line | Fields | Meaning |
|---|---|---|
| `purchase` | `index unit turns price` | `CargoMenu::unit_types1` and the `BuyUnit` price |
| `listprice` | `unit kind price` | list-row price (`kind` — `stationary`/`infantry`/`mobile`) |
| `upgrade_list` | `mask count unit…` | `PopulateTeamUnitsList`: filter mask (bit 0 ground, 1 air, 2 sea, 3 building, 4 combat), count and types in `IsBetterUnit` order |
| `rows` | `unit count (attr cost)…` | upgrade rows of a type (`attr` — `ATTRIB_*`: 0 attack, 1 rounds, 2 range, 3 armor, 4 hits, 5 speed, 6 scan, 8 ammo) and the first-step cost |

`unit` — `UnitType` index 0..92 (`resourcetable.hpp`).

## Result

* purchase list — **15** types;
* default upgrade list — **62** types (ground+air+sea+buildings, without the
  «combat only» filter);
* upgrade rows — up to 8 (attack/rounds/range/ammo/armor/hits/scan/speed),
  `ATTRIB_TURNS` is not added (`UPGRADE_CONTROL_9` is unused in the C++ port);
* Rust cross-check — 0 mismatches (`cargo test -p max_app --test cargo_vectors`).
