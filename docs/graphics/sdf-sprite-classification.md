# SDF sprite classification

Version 0.1 (SDF initiative) · 2026-12-14. The Analyst's classification of every
sprite of the M.A.X. unit set into the three signed-distance-field (SDF) classes
**A** (SDF required), **B** (SDF not required), **C** (SDF optional). The oracles
are read-only; the facts are verified against the actual assets and the render
code listed in §1.

## 1. Sources

- The 93 unit types — `game-client/crates/max_types/src/enums/unit_type.rs`
  (`UnitType`, discriminants `0x00–0x5C`, `UNIT_END = 0x5D = 93`) and the
  resource tokens in `UnitType::tag()`.
- The per-type property table — `game-client/crates/max_core/src/access/unit_types.rs`
  (`UNIT_TYPE_PROPERTIES`, 93 entries; the order matches `UnitType`).
- The sprite inventory — `game-assets/units/manifest.csv` (73 types) and
  `game-assets/effects/manifest.csv` (20 types). The strips live under
  `game-assets/units/sprites/` and `game-assets/effects/sprites/`, named
  `<TAG>_<W>x<H>[_<N>f][_mask].png` (the convention in `game-assets/README.md`).
- The `MAX.RES` statistics — `game-assets/README.md` §"By class": **92** body
  sprite strips (72 in `units/sprites`, 20 in `effects/sprites`) and **78** `S_*`
  shadow masks (72 + 6). `MASTER` is the single type of the 93 without a body
  sprite resource in `MAX.RES`.

## 2. Classification rules

| Class | Meaning | SDF |
|---|---|---|
| **A** | units, buildings, vehicles and ground covers with crisp, stable contours | required |
| **B** | terrain tiles, explosions, smoke, shadows and projectiles/trails — soft, transient or masks | not required |
| **C** | UI chrome, markers, cursors, portraits — drawn 1:1 / nearest | optional |

Class A is the sprite set whose shape could be rendered through a distance field
for smooth arbitrary-scale or silhouette rendering. Class B holds everything that
has no meaningful distance field: terrain tiles come from the `.WRL` maps (not
`MAX.RES` sprites), explosions and smoke are soft blobs, shadows are binary
darkening masks, and projectiles/trails are tiny transient effects. Class C is the
interface, which the remaster already commits to an exact nearest upscale
(`docs/development/remaster-hd.md` §R5) — SDF there is optional and out of scope
for v1.

## 3. Class A — SDF required (81 types)

### 3.1 Buildings and infrastructure (`0x00–0x0C`, 13)

| # | Token | UnitType |
|---|---|---|
| 0 | `COMMTWR` | `GoldRefinery` |
| 1 | `POWERSTN` | `PowerStation` |
| 2 | `POWGEN` | `PowerGenerator` |
| 3 | `BARRACKS` | `Barracks` |
| 4 | `SHIELDGN` | `MonopoleMine` |
| 5 | `RADAR` | `Radar` |
| 6 | `ADUMP` | `MaterialStorage` |
| 7 | `FDUMP` | `FuelStorage` |
| 8 | `GOLDSM` | `GoldVault` |
| 9 | `DEPOT` | `Depot` |
| 10 | `HANGAR` | `Hangar` |
| 11 | `DOCK` | `Dock` |
| 12 | `CNCT_4W` | `Connector` |

### 3.2 Ground covers, debris, decorations, road (`0x0D–0x15`, 9)

Lower priority than §3.1 and §3.3: these are ground-level and drawn under units,
but they have crisp contours and share the unit sprite pipeline.

| # | Token | UnitType |
|---|---|---|
| 13 | `LRGRUBLE` | `LargeRubble` |
| 14 | `SMLRUBLE` | `SmallRubble` |
| 15 | `LRGTAPE` | `LargeTape` |
| 16 | `SMLTAPE` | `SmallTape` |
| 17 | `LRGSLAB` | `LargeSlab` |
| 18 | `SMLSLAB` | `SmallSlab` |
| 19 | `LRGCONES` | `LargeCones` |
| 20 | `SMLCONES` | `SmallCones` |
| 21 | `ROAD` | `Road` |

### 3.3 Buildings, pads, turrets, mines (`0x16–0x2A`, 21)

| # | Token | UnitType |
|---|---|---|
| 22 | `LANDPAD` | `LandingPad` |
| 23 | `SHIPYARD` | `Shipyard` |
| 24 | `LIGHTPLT` | `LightVehiclePlant` |
| 25 | `LANDPLT` | `HeavyVehiclePlant` |
| 26 | `SUPRTPLT` | `SupportPlant` |
| 27 | `AIRPLT` | `AirUnitsPlant` |
| 28 | `HABITAT` | `Habitat` |
| 29 | `RESEARCH` | `ResearchCentre` |
| 30 | `GREENHSE` | `EcoSphere` |
| 31 | `RECCENTR` | `RecreationCenter` |
| 32 | `TRAINHAL` | `TrainingHall` |
| 33 | `WTRPLTFM` | `WaterPlatform` |
| 34 | `GUNTURRT` | `GunTurret` |
| 35 | `ANTIAIR` | `AntiAir` |
| 36 | `ARTYTRRT` | `Artillery` |
| 37 | `ANTIMSSL` | `MissileLauncher` |
| 38 | `BLOCK` | `ConcreteBlock` |
| 39 | `BRIDGE` | `Bridge` |
| 40 | `MININGST` | `MiningStation` |
| 41 | `LANDMINE` | `LandMine` |
| 42 | `SEAMINE` | `SeaMine` |

### 3.4 Mobile units (`0x31–0x53`, 35)

Vehicles, infantry, ships and aircraft — the primary SDF candidates.

| # | Token | UnitType |
|---|---|---|
| 49 | `CONSTRCT` | `Constructor` |
| 50 | `SCOUT` | `Scout` |
| 51 | `TANK` | `Tank` |
| 52 | `ARTILLRY` | `AssaultGun` |
| 53 | `ROCKTLCH` | `RocketLauncher` |
| 54 | `MISSLLCH` | `MissileCrawler` |
| 55 | `SP_FLAK` | `MobileAntiAir` |
| 56 | `MINELAYR` | `MineLayer` |
| 57 | `SURVEYOR` | `Surveyor` |
| 58 | `SCANNER` | `Scanner` |
| 59 | `SPLYTRCK` | `SupplyTruck` |
| 60 | `GOLDTRCK` | `GoldTruck` |
| 61 | `ENGINEER` | `Engineer` |
| 62 | `BULLDOZR` | `Bulldozer` |
| 63 | `REPAIR` | `RepairUnit` |
| 64 | `FUELTRCK` | `FuelTruck` |
| 65 | `CLNTRANS` | `ArmouredPersonnelCarrier` |
| 66 | `COMMANDO` | `Infiltrator` |
| 67 | `INFANTRY` | `Infantry` |
| 68 | `FASTBOAT` | `Escort` |
| 69 | `CORVETTE` | `Corvette` |
| 70 | `BATTLSHP` | `Gunboat` |
| 71 | `SUBMARNE` | `Submarine` |
| 72 | `SEATRANS` | `SeaTransport` |
| 73 | `MSSLBOAT` | `MissileCruiser` |
| 74 | `SEAMNLYR` | `SeaMineLayer` |
| 75 | `CARGOSHP` | `CargoShip` |
| 76 | `FIGHTER` | `Fighter` |
| 77 | `BOMBER` | `Bomber` |
| 78 | `AIRTRANS` | `AirTransport` |
| 79 | `AWAC` | `Awac` |
| 80 | `JUGGRNT` | `Juggernaut` |
| 81 | `ALNTANK` | `AlienTank` |
| 82 | `ALNASGUN` | `AlienAssaultGun` |
| 83 | `ALNPLANE` | `AlienPlane` |

### 3.5 Harvester and dead WALDO (`0x5B–0x5C`, 2)

| # | Token | UnitType |
|---|---|---|
| 91 | `HARVSTER` | `Harvester` |
| 92 | `WALDO` | `DeadWaldo` |

### 3.6 The placeholder (`0x30`, 1)

| # | Token | UnitType | Note |
|---|---|---|---|
| 48 | `MASTER` | `MasterBuilder` | no `MASTER`/`S_MASTER` resource in `MAX.RES` (`game-assets/units/manifest.csv`); nothing to generate |

Class A total: **81** types, of which **80** have a body sprite resource.

## 4. Class B — SDF not required (12 types + shadows + tiles)

### 4.1 Explosions (`0x2B–0x2F`, 5)

Soft blobs with no crisp contour; a distance field would be meaningless.

| # | Token | UnitType |
|---|---|---|
| 43 | `LNDEXPLD` | `LandExplosion` |
| 44 | `AIREXPLD` | `AirExplosion` |
| 45 | `SEAEXPLD` | `SeaExplosion` |
| 46 | `BLDEXPLD` | `BuildingExplosion` |
| 47 | `HITEXPLD` | `HitExplosion` |

### 4.2 Projectiles and trails (`0x54–0x5A`, 7)

Tiny, transient, mostly soft; no SDF benefit.

| # | Token | UnitType |
|---|---|---|
| 84 | `ROCKET` | `Rocket` |
| 85 | `TORPEDO` | `Torpedo` |
| 86 | `ALNMISSL` | `AlienMissile` |
| 87 | `ALNTBALL` | `AlienTankBall` |
| 88 | `ALNABALL` | `AlienArtilleryBall` |
| 89 | `RKTSMOKE` | `RocketSmoke` |
| 90 | `TRPBUBLE` | `TorpedoBubble` |

### 4.3 Shadows and terrain tiles (not `UnitType`)

- **Shadows** — 78 `S_*` resources (`game-assets/README.md` §"By class"). They are
  binary darkening masks, not pictures: `max_render::hd_sprites` treats the payload
  byte as the darkening-mask level and applies `Rgba::darken(SHADOW_BRIGHTNESS_LEVEL)`
  (`game-client/crates/max_render/src/hd_sprites.rs`, `draw_shadow_scaled`). A mask
  needs no SDF.
- **Terrain tiles** — `terrain_tile_*` tags, 2567 unique tiles across the 24 `.WRL`
  maps (`docs/development/remaster-hd.md` §R3). They are pre-baked RGBA (with index
  maps only for the cyclic water slots 96–127) and are not `MAX.RES` sprites.

Class B total: **12** `UnitType`s plus the shadow masks and terrain tiles.

## 5. Class C — SDF optional (UI / icons)

- **UI chrome** — 536 `MAX.RES` images (497 `SimpleImage` + 39 `BigImage`),
  tag `chrome_*` (`docs/development/remaster-hd.md` §R5).
- **Markers** — 99 resource/deposit markers (`RAWMSK*`/`FUELMK*`/`GOLDMK*`) + the
  `I_*` fallback icons.
- **Cursors** — 29 cursor resources (`HANDPTR`, `ARROW_*`, …).
- **Portraits** — `P_*` (300×240) and `A_*` (200×128) big images.

The game-frame interface stays an exact nearest `×S` upscale of the 1:1 layer
(`docs/development/remaster-hd.md` §R5), so SDF for class C is out of scope for v1.

## 6. Summary

| Class | Count | Contents |
|---|---:|---|
| A | 81 | 13 infrastructure + 9 ground covers + 21 buildings/pads/turrets/mines + 35 mobile units + 2 (harvester, `WALDO`) + `MASTER` (no sprite) |
| B | 12 | 5 explosions + 7 projectiles/trails; plus 78 shadow masks and the `.WRL` terrain tiles |
| C | — | 536 UI images + 99 markers + 29 cursors + portraits |

The v1 SDF target is **class A only**, and within class A the primary candidates
are §3.3 (buildings, turrets) and §3.4 (mobile units); §3.2 (ground covers) is a
deferred, lower-priority A subgroup.
