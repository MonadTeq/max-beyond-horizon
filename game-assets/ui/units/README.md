# M.A.X. units, buildings & effects — inventory

The complete inventory of the 93 `UnitType` entries of
*M.A.X.: Beyond Rust Horizon*, packaged as `game-assets/ui/units`. The page is
split into three sections — **Units** (`UNT.*`), **Buildings & stationary
structures** (`BLD.*`) and **Effects & decorations** (`EFF.*`). Each entry is
linked to a portrait frame in `i/<ID>.png`; units and buildings also show the
in-game HUD preview in `i/preview/<ID>.png` or `i/preview/<ID>.gif` (the
Preview column) and link a canonical sprite frame in `i/sprite/<ID>.png` (the
Sprite column). Effects have
sprites as well, but their table has no Preview or Sprite column: its Portrait
column shows the animated GIF `i/anim/<ID>.gif`.

Cross-checked against the **current Rust client**, not the oracle:

* the `UnitType` enum (`game-client/crates/max_types/src/enums/unit_type.rs`)
  — the 93 `ResourceID` variants (`0x00–0x5C`) and their resource tokens;
* the asset manifests `game-assets/units/manifest.csv` (73 entries) and
  `game-assets/effects/manifest.csv` (20 entries) — the authoritative source
  for what has a portrait (`P_*`), a sprite (`SC_UNITS`), a shadow (`S_*`) and
  an FLC animation (`F_*`);
* the classifier `docs/object-classifier.md` and the canonical names in
  `docs/unit-name-review.md` / `docs/domain-map.md`.

The oracle is cited only as the name/layout reference, exactly like the Rust
code does in its own comments.

## ID scheme

Every one of the 93 entries gets one canonical ID, prefixed by its section and
a zero-padded 4-digit ordinal assigned in `ResourceID` (enum) order:

* `UNT.NNNN` — a **Unit**: a mobile object (Ground / Amphibious / Air / Sea /
  Infantry / Alien) plus the three story decorations (`MASTER`, `HARVSTER`,
  `WALDO`). Range `UNT.0001–UNT.0038`.
* `BLD.NNNN` — a **Building or stationary structure**: the 2×2 buildings, the
  alien derelicts, the four turrets, the 1×1 stationary objects (generator,
  radar, storages, connector, road, landing pad, water platform, block,
  bridge) and the two mines. Range `BLD.0001–BLD.0035`.
* `EFF.NNNN` — an **Effect or decoration**: rubble, construction-site
  decorations (tape/slab/cones), explosions, projectiles and trails. Range
  `EFF.0001–EFF.0020`.

The three prefixes mirror the section split below. The **Type** column carries
the finer classifier value (`Ground`, `Building`, `Rubble`, …); the section
prefix is the coarse bucket, exactly like `Screen` vs `POPUP` in the screens
inventory. The ordinal is stable: it is the enum order, so a re-sort of the
assets does not renumber anything.

## Classification map

```
UNT.*  Units (mobile + story decorations)                                38
├─ Builder            UNT.0002 Constructor · UNT.0009 Mine Layer · UNT.0014 Engineer
│                     UNT.0015 Bulldozer · UNT.0027 Sea Mine Layer
├─ Ground combat      UNT.0004 Tank · UNT.0005 Assault Gun · UNT.0006 Rocket Launcher
│                     UNT.0007 Missile Crawler · UNT.0008 Mobile Anti-Air
├─ Amphibious         UNT.0003 Scout · UNT.0010 Surveyor · UNT.0018 Armoured Personnel Carrier
├─ Ground support     UNT.0011 Scanner · UNT.0012 Supply Truck · UNT.0013 Gold Truck
│                     UNT.0016 Repair Unit · UNT.0017 Fuel Truck
├─ Infantry           UNT.0019 Infiltrator · UNT.0020 Infantry
├─ Sea                UNT.0021 Escort · UNT.0022 Corvette · UNT.0023 Gunboat · UNT.0024 Submarine
│                     UNT.0025 Sea Transport · UNT.0026 Missile Cruiser · UNT.0028 Cargo Ship
├─ Air                UNT.0029 Fighter · UNT.0030 Ground Attack Plane · UNT.0031 Air Transport · UNT.0032 AWAC
├─ Alien              UNT.0033 Juggernaut · UNT.0034 Alien Tank · UNT.0035 Alien Assault Gun · UNT.0036 Alien Plane
└─ Story decoration   UNT.0001 Master Builder · UNT.0037 Harvester · UNT.0038 Dead Waldo

BLD.*  Buildings & stationary structures                                 35
├─ Building (2×2)     BLD.0001 Gold Refinery · BLD.0002 Power Station · BLD.0004 Barracks
│                     BLD.0010 Depot · BLD.0011 Hangar · BLD.0012 Dock · BLD.0016 Shipyard
│                     BLD.0017 Light Vehicle Plant · BLD.0018 Heavy Vehicle Plant · BLD.0020 Air Units Plant
│                     BLD.0021 Habitat · BLD.0022 Research Centre · BLD.0023 Eco-Sphere
│                     BLD.0025 Training Hall · BLD.0033 Mining Station
├─ Alien derelict     BLD.0005 Monopole Mine · BLD.0019 Support Plant · BLD.0024 Recreation Center
├─ Turret (1×1)       BLD.0027 Gun Turret · BLD.0028 Anti-Air · BLD.0029 Artillery · BLD.0030 Missile Launcher
├─ Stationary (1×1)   BLD.0003 Power Generator · BLD.0006 Radar · BLD.0007 Material Storage
│                     BLD.0008 Fuel Storage · BLD.0009 Gold Vault · BLD.0013 Connector
│                     BLD.0014 Road · BLD.0015 Landing Pad · BLD.0026 Water Platform
│                     BLD.0031 Concrete Block · BLD.0032 Bridge
└─ Mine               BLD.0034 Land Mine · BLD.0035 Sea Mine

EFF.*  Effects & decorations                                             20
├─ Rubble             EFF.0001 Large Rubble · EFF.0002 Small Rubble
├─ Decoration         EFF.0003 Large Tape · EFF.0004 Small Tape · EFF.0005 Large Slab
│                     EFF.0006 Small Slab · EFF.0007 Large Cones · EFF.0008 Small Cones
├─ Explosion          EFF.0009 Land · EFF.0010 Air · EFF.0011 Sea · EFF.0012 Building · EFF.0013 Hit
├─ Projectile         EFF.0014 Rocket · EFF.0015 Torpedo · EFF.0016 Alien Missile
│                     EFF.0017 Alien Tank Ball · EFF.0018 Alien Artillery Ball
└─ Trail              EFF.0019 Rocket Smoke · EFF.0020 Torpedo Bubble
```

Remarks:

* **Turrets** (`GUNTURRT`, `ANTIAIR`, `ARTYTRRT`, `ANTIMSSL`) are 1×1 by flags
  but are listed as buildings semantically (owner decision in
  `object-classifier.md`); **mines** (`LANDMINE`, `SEAMINE`) are stationary
  units, not buildings.
* **Alien derelicts** (`SHIELDGN`/Monopole Mine, `SUPRTPLT`/Support Plant,
  `RECCENTR`/Recreation Center) are not buildable by the player; they spawn
  only via the "Alien Derelicts" option for `PLAYER_TEAM_ALIEN`.
* **Story decorations** (`MASTER`, `HARVSTER`, `WALDO`) are removed/hidden;
  they are recorded here as special objects of the story missions, not as
  playable units.
* The coarse three-way split (Units / Buildings / Effects) is the UI view of
  `object-classifier.md`: `Unit` → `UNT.*` or `BLD.*` by mobility, `Non-unit`
  (Effect / Decoration) → `EFF.*`.

## Counts

| Metric | Value |
|---|---|
| Total `UnitType` entries | **93** |
| Units (`UNT.*`) | **38** |
| Buildings & stationary (`BLD.*`) | **35** |
| Effects & decorations (`EFF.*`) | **20** |
| With a frame (`i/<ID>.png`) | **92** |
| With a HUD preview (`i/preview/<ID>.png` / `.gif`) | **70** |
| — animated GIF (multi-frame FLC) | **35** |
| — static PNG (single-frame FLC) | **35** |
| With a sprite in the Sprite column (`i/sprite/<ID>.png`) | **72** |
| With an animated GIF (`i/anim/<ID>.gif`) | **20** |
| Without a frame (TODO-i) | **1** |

## Frames

A frame lives in `i/<ID>.png` and is the **portrait** of the entry — the
300×240 own-palette `P_*` FLC portrait extracted from `MAX.RES`, or the
**fallback** first-frame portrait (`game-assets/{units,effects}/<TOKEN>/portrait.png`)
when there is no `P_*` resource. The frames for this inventory were copied from
those two `portrait.png` sets (2026-12-15):

| Source | `portrait.png` | Meaning |
|---|---|---|
| `P_*` resource | `game-assets/units/<TOKEN>/portrait.png` | the real FLC portrait (own palette) |
| fallback | `game-assets/units/<TOKEN>/portrait.png` (HARVSTER, WALDO) | first sprite frame, scaled |
| fallback | `game-assets/effects/<TOKEN>/portrait.png` (all 20 effects) | first sprite frame, scaled |

Every entry has a frame **except** `UNT.0001` (`MASTER`), which has no
`P_*`, no sprite and no FLC in the resources — see [TODO-i](#todo-i).

The additional image sources per entry (sprite `SC_UNITS`, shadow `S_*`, FLC
`F_*`, the HD remaster) are listed in [Image sources](#image-sources). The
isolation shots (a real in-game capture of each unit, per AGENTS.md rule 8) are
deferred to the next phase.

## Preview

The **Preview** column of the Units and Buildings tables links
`i/preview/<ID>.png` for a single-frame FLC and `i/preview/<ID>.gif` for a
multi-frame FLC — the **in-game top-left HUD corner portrait**
(`WINDOW_CORNER_FLIC`, 128×128), not the `P_*` portrait and not the `A_*`
armory portrait. In the game the corner window is filled black and then shows
the selected unit's `F_*` FLC through the **window palette** (`FRAMEPIC`, not
the FLC's own palette), 1:1 at the top-left; playback is frozen on frame 0 by
default and starts on a click. The catalog shows the complete FLC playback as a
looping GIF for the 35 multi-frame units and the frame as a static PNG for the
35 single-frame buildings:

| Aspect | Value |
|---|---|
| Resource | `F_*` FLC (`Unit::GetFlicsAnimation()`), `*.FLC` next to `MAX.RES` |
| Image | all FLC frames, 128×128, black canvas, fully opaque; 15 FPS, looping GIF (35 units) or static PNG (35 buildings) |
| Palette | window palette (`FRAMEPIC`) |
| Source file | `game-assets/units/<TOKEN>/preview.png` or `preview.gif` (`unit.json` → `animation.preview`) |
| Generator | `qa/tools/max-resources-exporter` (the FLC export path) |

70 of the 73 units and buildings have an FLC and therefore a preview.
`UNT.0001` (`MASTER`), `UNT.0037` (`HARVSTER`) and `UNT.0038` (`WALDO`) have no
FLC and carry the `no preview` badge. The 20 effects have no FLC either and
their table has no Preview column.

## Sprites

The **Sprite** column of the Units and Buildings tables links
`i/sprite/<ID>.png` — a canonical in-game frame of the `SC_UNITS` sprite. Most
entries copy the first body frame; thirteen entries use a state the main frame
does not show, composed from the same exported frames (2026-12-15; `AWAC`,
`FASTBOAT` and `ALNTANK` added 2026-12-16):

| Source | Path | Meaning |
|---|---|---|
| unit / building | `game-assets/units/<TOKEN>/sprites/frame_000.png` | first frame of the `SC_UNITS` sprite sheet |
| effect (not shown) | `game-assets/effects/<TOKEN>/sprites/frame_000.png` | first frame of the effect sprite |
| `TANK`, `SP_FLAK`, `BATTLSHP` | `sprites/frame_000.png` + `turret/frame_008.png` | hull frame 0 with turret frame 0 (same facing); the turret hot spot is shifted by `angle_offsets[0]` |
| `FASTBOAT`, `ALNTANK` | `sprites/frame_000.png` + `turret/frame_008.png` | hull frame 0 plus the angle-0 gun turret; the body-only frame had no turret |
| `AWAC` | `sprites/frame_000.png` + `turret/frame_008.png` | hull frame 0 plus the angle-0 radar dish (`turret_image_base = 8`, `SPINNING_TURRET`, 30-frame turret sheet); the body-only frame had no radar |
| `GUNTURRT`, `ANTIAIR`, `ARTYTRRT`, `ANTIMSSL` | `sprites/frame_000.png` + `turret/frame_001.png` | the shared empty hull frame plus the angle-0 turret (`turret_image_base = 1`); the canvas is the union of the two frame rectangles, so a barrel above the hull is kept |
| `SCANNER` | `sprites/frame_000.png` + `turret/frame_008.png` | hull frame 0 plus the angle-0 radar dish (`turret_image_base = 8`, `SPINNING_TURRET`); the body-only frame had no radar |
| `CLNTRANS` (land), `SUBMARNE` (surfaced) | resource frame 8 | the land / surfaced block (frames 8–15) of the 16-frame resource; `CLNTRANS` is extracted from `MAX.RES` because `D_MOBILE` declares only frames 0–7 |

The turret composition follows the renderer (`render/sprites.rs`): the hull
and the turret are placed by their own hot spots, and the turret anchor is the
hull anchor shifted by `angle_offsets[body_angle]`. The `BATTLSHP` body frame 0
is the gunboat hull without the cannon; the cannon lives in the turret sheet.
The four stationary turrets
share one empty hull frame — the mounting socket — which is why the body-only
preview was identical for all four; the gun lives in the separate turret sheet.
Every type with `TURRET_SPRITE` or `SPINNING_TURRET` (`TANK`, `SP_FLAK`,
`BATTLSHP`, `GUNTURRT`, `ANTIAIR`, `ARTYTRRT`, `ANTIMSSL`, `SCANNER`,
`FASTBOAT`, `AWAC`, `ALNTANK`) is composed by
`game-client/tools/gen_stationary_turret_previews.py`: hull frame 0 plus the
angle-0 turret frame, placed at the hot spots and shifted by
`angle_offsets[0]`. The land and surfaced frames match
`UnitInfo::SetSpriteFrameForTerrain`, where `CLNTRANS` uses
`image_base = 8` on land and `SUBMARNE` uses the second eight-frame block when
surfaced.

The `SC_UNITS` token and the sheet geometry are in [Image sources](#image-sources);
the extracted sheet is `game-assets/{units,effects}/sprites/<TOKEN>_<W>x<H>_<F>f.png`.
All 72 units and buildings that have a sprite are covered; `UNT.0001`
(`MASTER`) has no sprite (`no sprite` badge). The 20 effects also have sprites,
but the Effects table deliberately omits the Sprite column and shows the
animated GIF in its Portrait column (see [Effect animations](#effect-animations)).
Clicking a Preview image opens the same lightbox as the Portrait and Sprite
columns (native size, pixelated).

## Effect animations

The Effects table displays each of the 20 effects as an animated GIF,
`i/anim/EFF.NNNN.gif`. The GIFs are built from the `SC_UNITS` body frames
`game-assets/effects/<TOKEN>/sprites/frame_*.png`; the generator is
`game-client/tools/gen_effect_gifs.py`. Every frame is placed on a common
canvas by its `hotx`/`hoty` hot spot from `sprites/sprite.json`, the same anchor
the renderer uses, so the animation does not jitter. The projectile frame sets
(`ROCKET`, `TORPEDO`, `ALNMISSL`) encode the eight facings and their animation
phases; their GIFs cycle the exported sequence at the same delay as a sprite
tour.

| Aspect | Value |
|---|---|
| Source frames | `game-assets/effects/<TOKEN>/sprites/frame_*.png` (`SC_UNITS` body frames, 170 in total) |
| Frame alignment | `hotx`/`hoty` hot spot of each frame (`sprites/sprite.json`) |
| Frame delay | **80 ms** — the oracle advances an effect frame at every second 24 Hz tick (`UnitsManager_ProgressExplosion`, `moved & 0x01`), about 83 ms; GIF delay granularity is 10 ms. The `RKTSMOKE`/`TRPBUBLE` particles use the same clock |
| Loop | infinite |
| Palette | exact per-effect palette, no dithering (at most 86 opaque colors per effect) |
| Background | transparent index 0; the source frames use only 0/255 alpha, so the edges stay crisp on the dark page and in the lightbox |
| Holds | EFF.0006 Small Slab, EFF.0007 Large Cones and EFF.0008 Small Cones have one source frame; their GIF holds it in two frames so every preview has more than one frame |

| ID | Token | Source frames | GIF frames | Canvas | GIF bytes |
|---|---|---|---|---|---|
| `EFF.0001` | `LRGRUBLE` | 2 | 2 | 128×127 | 12,101 |
| `EFF.0002` | `SMLRUBLE` | 5 | 5 | 63×63 | 8,770 |
| `EFF.0003` | `LRGTAPE` | 2 | 2 | 127×127 | 3,452 |
| `EFF.0004` | `SMLTAPE` | 2 | 2 | 64×64 | 2,578 |
| `EFF.0005` | `LRGSLAB` | 5 | 5 | 127×127 | 21,831 |
| `EFF.0006` | `SMLSLAB` | 1 | 2 | 63×63 | 3,115 |
| `EFF.0007` | `LRGCONES` | 1 | 2 | 117×117 | 1,619 |
| `EFF.0008` | `SMLCONES` | 1 | 2 | 53×53 | 1,239 |
| `EFF.0009` | `LNDEXPLD` | 14 | 14 | 114×108 | 29,921 |
| `EFF.0010` | `AIREXPLD` | 14 | 14 | 137×121 | 25,312 |
| `EFF.0011` | `SEAEXPLD` | 14 | 14 | 114×108 | 27,934 |
| `EFF.0012` | `BLDEXPLD` | 28 | 28 | 307×194 | 142,075 |
| `EFF.0013` | `HITEXPLD` | 5 | 5 | 37×33 | 5,045 |
| `EFF.0014` | `ROCKET` | 16 | 16 | 27×27 | 15,022 |
| `EFF.0015` | `TORPEDO` | 16 | 16 | 19×19 | 13,989 |
| `EFF.0016` | `ALNMISSL` | 32 | 32 | 30×30 | 31,000 |
| `EFF.0017` | `ALNTBALL` | 2 | 2 | 15×15 | 1,806 |
| `EFF.0018` | `ALNABALL` | 2 | 2 | 21×21 | 1,956 |
| `EFF.0019` | `RKTSMOKE` | 5 | 5 | 25×22 | 4,760 |
| `EFF.0020` | `TRPBUBLE` | 3 | 3 | 18×15 | 2,591 |

Total: **20 GIFs**, **173 GIF frames** (170 source frames plus the three held
frames), **356,116 bytes** (about 348 KiB). The EFF portrait PNGs remain in
`i/` as the fallback frames; the catalog's Effects Portrait column points at the
GIFs. Clicking an effect GIF opens the same lightbox, which copies the `src`
and therefore keeps the animation running.

## TODO-i

Entries without a ready frame (to be shot later):

| ID | Token | Name | Why |
|---|---|---|---|
| `UNT.0001` | `MASTER` | Master Builder | no `P_*` portrait, no `SC_UNITS` sprite, no FLC in `MAX.RES` (removed/hidden story decoration) |

## Image sources

Per entry — the portrait (`P_*`), the `SC_UNITS` sprite token and the FLC
animation (`F_*`). `fallback` means the portrait is the first sprite frame
scaled (no `P_*`); `—` means the resource does not exist.

### Units

| ID | Token | Name | Portrait | Sprite | FLC |
|---|---|---|---|---|---|
| `UNT.0001` | `MASTER` | Master Builder | — | `MASTER` | — |
| `UNT.0002` | `CONSTRCT` | Constructor | `P_CONTRC` | `CONSTRCT` | `F_CONSTR` |
| `UNT.0003` | `SCOUT` | Scout | `P_SCOUT` | `SCOUT` | `F_SCOUT` |
| `UNT.0004` | `TANK` | Tank | `P_TANK` | `TANK` | `F_TANK` |
| `UNT.0005` | `ARTILLRY` | Assault Gun | `P_ARTY` | `ARTILLRY` | `F_ARTILL` |
| `UNT.0006` | `ROCKTLCH` | Rocket Launcher | `P_ROCKET` | `ROCKTLCH` | `F_ROCKTL` |
| `UNT.0007` | `MISSLLCH` | Missile Crawler | `P_MISSIL` | `MISSLLCH` | `F_MISSLL` |
| `UNT.0008` | `SP_FLAK` | Mobile Anti-Air | `P_AA` | `SP_FLAK` | `F_FLAK` |
| `UNT.0009` | `MINELAYR` | Mine Layer | `P_MNELAY` | `MINELAYR` | `F_MINELA` |
| `UNT.0010` | `SURVEYOR` | Surveyor | `P_SURVEY` | `SURVEYOR` | `F_SURVEY` |
| `UNT.0011` | `SCANNER` | Scanner | `P_SCANNR` | `SCANNER` | `F_SCANNE` |
| `UNT.0012` | `SPLYTRCK` | Supply Truck | `P_SPLYTR` | `SPLYTRCK` | `F_SPLYTR` |
| `UNT.0013` | `GOLDTRCK` | Gold Truck | `P_GOLDTR` | `GOLDTRCK` | `F_GOLDTR` |
| `UNT.0014` | `ENGINEER` | Engineer | `P_ENGINR` | `ENGINEER` | `F_ENGINE` |
| `UNT.0015` | `BULLDOZR` | Bulldozer | `P_BULLDZ` | `BULLDOZR` | `F_BULLDO` |
| `UNT.0016` | `REPAIR` | Repair Unit | `P_REPAIR` | `REPAIR` | `F_REPAIR` |
| `UNT.0017` | `FUELTRCK` | Fuel Truck | `P_FUELTR` | `FUELTRCK` | `F_FUELTR` |
| `UNT.0018` | `CLNTRANS` | Armoured Personnel Carrier | `P_COLNST` | `CLNTRANS` | `F_CLNTRA` |
| `UNT.0019` | `COMMANDO` | Infiltrator | `P_COMMAN` | `COMMANDO` | `F_COMMAN` |
| `UNT.0020` | `INFANTRY` | Infantry | `P_INFANT` | `INFANTRY` | `F_INFANT` |
| `UNT.0021` | `FASTBOAT` | Escort | `P_ESCORT` | `FASTBOAT` | `F_FASTBO` |
| `UNT.0022` | `CORVETTE` | Corvette | `P_CORVET` | `CORVETTE` | `F_CORVET` |
| `UNT.0023` | `BATTLSHP` | Gunboat | `P_GUNBT` | `BATTLSHP` | `F_BATTLS` |
| `UNT.0024` | `SUBMARNE` | Submarine | `P_SUB` | `SUBMARNE` | `F_SUBMAR` |
| `UNT.0025` | `SEATRANS` | Sea Transport | `P_SEATRN` | `SEATRANS` | `F_SEATRA` |
| `UNT.0026` | `MSSLBOAT` | Missile Cruiser | `P_MSLCR` | `MSSLBOAT` | `F_MSSLBO` |
| `UNT.0027` | `SEAMNLYR` | Sea Mine Layer | `P_SEAMNL` | `SEAMNLYR` | `F_SEAMNL` |
| `UNT.0028` | `CARGOSHP` | Cargo Ship | `P_CARGOS` | `CARGOSHP` | `F_CARGOS` |
| `UNT.0029` | `FIGHTER` | Fighter | `P_FIGHTR` | `FIGHTER` | `F_FIGHTE` |
| `UNT.0030` | `BOMBER` | Ground Attack Plane | `P_BOMBER` | `BOMBER` | `F_BOMBER` |
| `UNT.0031` | `AIRTRANS` | Air Transport | `P_AIRTRN` | `AIRTRANS` | `F_AIRTRA` |
| `UNT.0032` | `AWAC` | AWAC | `P_AWAC` | `AWAC` | `F_AWAC` |
| `UNT.0033` | `JUGGRNT` | Juggernaut | `P_JUGGER` | `JUGGRNT` | `F_JUGGRN` |
| `UNT.0034` | `ALNTANK` | Alien Tank | `P_ALNTAN` | `ALNTANK` | `F_ALNTAN` |
| `UNT.0035` | `ALNASGUN` | Alien Assault Gun | `P_ALNASG` | `ALNASGUN` | `F_ALNASG` |
| `UNT.0036` | `ALNPLANE` | Alien Plane | `P_ALNPLA` | `ALNPLANE` | `F_ALNPLA` |
| `UNT.0037` | `HARVSTER` | Harvester | fallback | `HARVSTER` | — |
| `UNT.0038` | `WALDO` | Dead Waldo | fallback | `WALDO` | — |

### Buildings & stationary structures

| ID | Token | Name | Portrait | Sprite | FLC |
|---|---|---|---|---|---|
| `BLD.0001` | `COMMTWR` | Gold Refinery | `P_TRANSP` | `COMMTWR` | `F_COMMT` |
| `BLD.0002` | `POWERSTN` | Power Station | `P_POWSTN` | `POWERSTN` | `F_POWERS` |
| `BLD.0003` | `POWGEN` | Power Generator | `P_POWGEN` | `POWGEN` | `F_POWGEN` |
| `BLD.0004` | `BARRACKS` | Barracks | `P_BARRCK` | `BARRACKS` | `F_BARRAC` |
| `BLD.0005` | `SHIELDGN` | Monopole Mine | `P_SHIELD` | `SHIELDGN` | `F_SHIELD` |
| `BLD.0006` | `RADAR` | Radar | `P_RADAR` | `RADAR` | `F_RADAR` |
| `BLD.0007` | `ADUMP` | Material Storage | `P_SMSTOR` | `ADUMP` | `F_ADUMP` |
| `BLD.0008` | `FDUMP` | Fuel Storage | `P_SMFUEL` | `FDUMP` | `F_FDUMP` |
| `BLD.0009` | `GOLDSM` | Gold Vault | `P_SMVLT` | `GOLDSM` | `F_GOLDSM` |
| `BLD.0010` | `DEPOT` | Depot | `P_DEPOT` | `DEPOT` | `F_DEPOT` |
| `BLD.0011` | `HANGAR` | Hangar | `P_HANGAR` | `HANGAR` | `F_HANGAR` |
| `BLD.0012` | `DOCK` | Dock | `P_DOCK` | `DOCK` | `F_DOCK` |
| `BLD.0013` | `CNCT_4W` | Connector | `P_CONNEC` | `CNCT_4W` | `F_CNCT4W` |
| `BLD.0014` | `ROAD` | Road | `P_ROAD` | `ROAD` | `F_ROAD` |
| `BLD.0015` | `LANDPAD` | Landing Pad | `P_LANDPD` | `LANDPAD` | `F_LANDPA` |
| `BLD.0016` | `SHIPYARD` | Shipyard | `P_SHIPYD` | `SHIPYARD` | `F_SHIPYA` |
| `BLD.0017` | `LIGHTPLT` | Light Vehicle Plant | `P_LGHTPL` | `LIGHTPLT` | `F_LIGHTP` |
| `BLD.0018` | `LANDPLT` | Heavy Vehicle Plant | `P_HVYPLT` | `LANDPLT` | `F_LANDPL` |
| `BLD.0019` | `SUPRTPLT` | Support Plant | `P_LIFESP` | `SUPRTPLT` | `F_SUPRTP` |
| `BLD.0020` | `AIRPLT` | Air Units Plant | `P_AIRPLT` | `AIRPLT` | `F_AIRPLT` |
| `BLD.0021` | `HABITAT` | Habitat | `P_HABITA` | `HABITAT` | `F_HABITA` |
| `BLD.0022` | `RESEARCH` | Research Centre | `P_RESEAR` | `RESEARCH` | `F_RESEAR` |
| `BLD.0023` | `GREENHSE` | Eco-Sphere | `P_GREENH` | `GREENHSE` | `F_GREENH` |
| `BLD.0024` | `RECCENTR` | Recreation Center | `P_RECCTR` | `RECCENTR` | `F_RECCEN` |
| `BLD.0025` | `TRAINHAL` | Training Hall | `P_TRNHLL` | `TRAINHAL` | `F_TRAINH` |
| `BLD.0026` | `WTRPLTFM` | Water Platform | `P_WATER` | `WTRPLTFM` | `F_WTRPLT` |
| `BLD.0027` | `GUNTURRT` | Gun Turret | `P_GUNTUR` | `GUNTURRT` | `F_GUNTUR` |
| `BLD.0028` | `ANTIAIR` | Anti-Air | `P_FXAA` | `ANTIAIR` | `F_ANTIAI` |
| `BLD.0029` | `ARTYTRRT` | Artillery | `P_ARTYTR` | `ARTYTRRT` | `F_ARTYTR` |
| `BLD.0030` | `ANTIMSSL` | Missile Launcher | `P_FXROCK` | `ANTIMSSL` | `F_ANTIMS` |
| `BLD.0031` | `BLOCK` | Concrete Block | `P_BLOCK` | `BLOCK` | `F_BLOCK` |
| `BLD.0032` | `BRIDGE` | Bridge | `P_BRIDGE` | `BRIDGE` | `F_BRIDGE` |
| `BLD.0033` | `MININGST` | Mining Station | `P_MINING` | `MININGST` | `F_MINING` |
| `BLD.0034` | `LANDMINE` | Land Mine | `P_LANDMN` | `LANDMINE` | `F_LANDMI` |
| `BLD.0035` | `SEAMINE` | Sea Mine | `P_SEAMIN` | `SEAMINE` | `F_SEAMIN` |

### Effects & decorations

| ID | Token | Name | Portrait | Sprite | FLC |
|---|---|---|---|---|---|
| `EFF.0001` | `LRGRUBLE` | Large Rubble | fallback | `LRGRUBLE` | — |
| `EFF.0002` | `SMLRUBLE` | Small Rubble | fallback | `SMLRUBLE` | — |
| `EFF.0003` | `LRGTAPE` | Large Tape | fallback | `LRGTAPE` | — |
| `EFF.0004` | `SMLTAPE` | Small Tape | fallback | `SMLTAPE` | — |
| `EFF.0005` | `LRGSLAB` | Large Slab | fallback | `LRGSLAB` | — |
| `EFF.0006` | `SMLSLAB` | Small Slab | fallback | `SMLSLAB` | — |
| `EFF.0007` | `LRGCONES` | Large Cones | fallback | `LRGCONES` | — |
| `EFF.0008` | `SMLCONES` | Small Cones | fallback | `SMLCONES` | — |
| `EFF.0009` | `LNDEXPLD` | Land Explosion | fallback | `LNDEXPLD` | — |
| `EFF.0010` | `AIREXPLD` | Air Explosion | fallback | `AIREXPLD` | — |
| `EFF.0011` | `SEAEXPLD` | Sea Explosion | fallback | `SEAEXPLD` | — |
| `EFF.0012` | `BLDEXPLD` | Building Explosion | fallback | `BLDEXPLD` | — |
| `EFF.0013` | `HITEXPLD` | Hit Explosion | fallback | `HITEXPLD` | — |
| `EFF.0014` | `ROCKET` | Rocket | fallback | `ROCKET` | — |
| `EFF.0015` | `TORPEDO` | Torpedo | fallback | `TORPEDO` | — |
| `EFF.0016` | `ALNMISSL` | Alien Missile | fallback | `ALNMISSL` | — |
| `EFF.0017` | `ALNTBALL` | Alien Tank Ball | fallback | `ALNTBALL` | — |
| `EFF.0018` | `ALNABALL` | Alien Artillery Ball | fallback | `ALNABALL` | — |
| `EFF.0019` | `RKTSMOKE` | Rocket Smoke | fallback | `RKTSMOKE` | — |
| `EFF.0020` | `TRPBUBLE` | Torpedo Bubble | fallback | `TRPBUBLE` | — |

Notes on the sources:

* The **sprite** column is the `SC_UNITS` token; the extracted sheet lives at
  `game-assets/{units,effects}/sprites/<TOKEN>_<W>x<H>_<F>f.png` and the per-frame
  frames at `game-assets/{units,effects}/<TOKEN>/sprites/frame_*.png`. The
  inventory's Sprite column links the first of those frames (`i/sprite/<ID>.png`);
  the effect frames are not shown. The `D_*` data resource behind the token is
  in `<TOKEN>/unit.json` (`sources.data`).
* The **FLC** column is the `F_*` animation in `MAX.RES` (its `.FLC` file is in
  `<TOKEN>/unit.json` → `animation.source_file`). Effects, decorations and the
  story decorations have no FLC (`flics_animation = INVALID_ID`).
* The **Preview** is that FLC's frames through the window palette, on a
  128×128 canvas (a static PNG for a single-frame FLC, an animated GIF for a
  multi-frame FLC) — there is no separate resource; see [Preview](#preview).
* The **HD remaster** source frames are
  `game-assets/hd/sources_x2/unit_sprite_<TOKEN>_NNN_x2.png` (the ×2 upscale
  sources); they exist per-frame for most entries and are not the portrait.
* `SEAMINE` and `SUBMARNE` have no shadow (`S_*` missing in the archive); a
  shadow mask is therefore absent for those two sprites.
* The `art-bank` QA tool (`qa/tools/art-bank`) writes its preview to
  `target/ai-ui` — a build output, not committed; there is no committed preview
  sheet to link.
