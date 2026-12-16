# game-assets/effects — the M.A.X. effect reference export

The effect `UnitType`s: the explosions (`LNDEXPLD`, `HITEXPLD`, `BLDEXPLD`,
`AIREXPLD`, `SEAEXPLD`), the smoke (`RKTSMOKE`), the rockets and projectiles (`ROCKET`,
`TORPEDO`, `ALNMISSL`, `ALNTBALL`, `ALNABALL`) and the debris (`LRGRUBLE`,
`SMLRUBLE`, `LRGCONES`, …). They are ordinary `UnitType`s in the original data —
the simulation spawns them — but they carry no `SC_UNITS` portrait and no FLC, so a
directory holds the sprite frames, the shadow and a fallback portrait frame.

The units live in `game-assets/units/` with the same layout: one exporter, one
`SC_UNITS` check.

```text
game-assets/effects/
├── README.md            this file (in git)
├── manifest.csv         a row per type: tags, frames, the portrait, FLC (in git)
├── LRGRUBLE/
│   ├── sprites/       frame_XXX.png (the frames), sheet.png (the strip), sprite.json
│   ├── shadow/        the S_* shadow frames (where the type has one)
│   ├── portrait.png   the fallback frame (the first sprite frame, ×S on black)
│   └── unit.json      the type/name/flags/sources/sizes
└── …
```

The `<TAG>/` directories are the export itself: they are not committed to git
(`.gitignore` → `game-assets/effects/*/`), because they are regenerated from the game
data. `README.md` and `manifest.csv` are committed.

## How to regenerate

From the repository root:

```sh
cd qa/tools/max-resources-exporter
cargo run --release
```

The default paths are relative to the tool directory (three levels below the
repository root): `../../../origins/max-original/MAX.RES`,
`../../../origins/max-original/COLOR.PAL`, `../../../origins/max-original/*.FLC`,
`../../../game-client/crates/max_app/data/cargo_unit_data.json`,
`../../../origins/max-cpp-port/assets/PATCHES.RES` for the `SC_UNITS` cross-check,
the output — `../../../game-assets` (both class roots). Any path is overridden by a
flag:

```sh
cargo run --release -- \
  --res ../../../origins/max-original/MAX.RES \
  --pal ../../../origins/max-original/COLOR.PAL \
  --flc-dir ../../../origins/max-original \
  --units ../../../game-client/crates/max_app/data/cargo_unit_data.json \
  --patches ../../../origins/max-cpp-port/assets/PATCHES.RES \
  --out ../../../game-assets \
  --only TANK,MININGST
```

Without `--patches` the `SC_UNITS` cross-check is skipped (the mapping is still
read from `cargo_unit_data.json`). A repeated run is **idempotent**: the files are
rewritten with the same bytes, and everything extra in the type directories (and
the directories of types absent among the 93) is deleted — no garbage remains.

## The last export statistics

| Metric | Value |
|---|---:|
| The types in `effects/` | **20** |
| — buildings / mobile | 4 / 16 |
| Directories in `effects/` | 20 |
| The PNGs total | **225** |
| The directory volume | 0.8 MB |
| The hull frames | 170 |
| The turret frames | 0 |
| The shot frames | 0 |
| The connector frames | 0 |
| The shadow frames | 15 |
| The `P_*` portraits (300×240) | **0** |
| The fallback portraits (a sprite frame) | 20 |
| The types without `portrait.png` at all | 0 |
| The types with an FLC animation | **0** (0 different `.FLC`) |
| The types with a HUD preview | **0** (0 animated `.gif`, 0 static `.png`) |
| The types without an animation | 20 |
| The `SC_UNITS` cross-check | ✔ 93 entries, 465 fields |

### Who has no `P_*` portrait

The service and "common" types (debris, covers, explosions, rockets, `WALDO`): in
`SC_UNITS` they have `portrait = INVALID_ID`. For them `portrait.png` is a fallback from
the first sprite frame, scaled by an integer factor on a black background
(`unit.json` → `portrait.source = "fallback"`, `portrait.scale`).

20 type(s): `LRGRUBLE`, `SMLRUBLE`, `LRGTAPE`, `SMLTAPE`, `LRGSLAB`, `SMLSLAB`, `LRGCONES`, `SMLCONES`, `LNDEXPLD`, `AIREXPLD`, `SEAEXPLD`, `BLDEXPLD`, `HITEXPLD`, `ROCKET`, `TORPEDO`, `ALNMISSL`, `ALNTBALL`, `ALNABALL`, `RKTSMOKE`, `TRPBUBLE`

### Who has no FLC animation

Most of them have `flics_animation = INVALID_ID` (the effects, rockets, debris,
`HARVSTER`, `WALDO`); `MASTER` has the `F_MASTER` tag, but the resource itself (and the
file) is absent from the game data. Such types have no `animation/` directory
(in `unit.json` → `animation: null`).

20 type(s): `LRGRUBLE`, `SMLRUBLE`, `LRGTAPE`, `SMLTAPE`, `LRGSLAB`, `SMLSLAB`, `LRGCONES`, `SMLCONES`, `LNDEXPLD`, `AIREXPLD`, `SEAEXPLD`, `BLDEXPLD`, `HITEXPLD`, `ROCKET`, `TORPEDO`, `ALNMISSL`, `ALNTBALL`, `ALNABALL`, `RKTSMOKE`, `TRPBUBLE`

## How it works

* **The sprites** — `max_assets::sprite`, the multi-frame RLE from `MAX.RES`.
  The hull frames come by `image_base..+image_count` from `D_*`
  (`max_assets::sprite::FrameInfo`), the turret/shot/connectors — by
  `turret_image_base`/`firing_image_base`/`connector_image_base` from the same
  `D_*`. The pixels — the `COLOR.PAL` indices (6-bit → ×4), the skipped RLE
  pixels are transparent.
* **The strip** `sprites/sheet.png` — the horizontal hull-frame layout by the hot
  point, as in `game-assets/README.md` §"The frame strip" (for
  `INFANTRY`/`COMMANDO` it is up to ~25 000 px wide: 200 frames, the cell extends
  by the hot point).
* **The shadow** `S_*` — a mask: black, the alpha 160.
* **The portrait** `P_*` — a 300×240 big image; the indices are converted by the
  **window palette** (`FRAMEPIC`), like the port's `CargoMenu`/`BuildMenu`
  (`WindowManager_LoadBigImage(..., palette_from_image = false)`). The `P_*` own
  palette differs from the window palette by units in the low bits — the picture is
  the same.
* **The FLC** — `F_*` from `MAX.RES` is a file reference (`tank03.flc`); the frames
  are decoded by `max_assets::flic` and written as PNGs by the frame's own
  `COLOR_256` palette, `animation.gif` is assembled by its own GIF89a encoder
  (`src/gif.rs`: LZW + the per-frame local palettes), the source `.FLC` is copied
  next to it.
* **The HUD preview** — the same FLC frames with the indices through the **window
  palette** (`FRAMEPIC`), 1:1 at the top-left of a black 128×128 canvas; a single
  frame becomes `preview.png`, a multi-frame FLC becomes the looping `preview.gif`
  at the game's 15 FPS: the `WINDOW_CORNER_FLIC` portrait the game shows when the
  unit is selected (frozen on frame 0 until clicked).
* **`sprite.json`** — 1:1 with `FrameInfo`: `image_base`, `image_count`,
  `turret_image_*`, `firing_image_*`, `connector_image_*`, `angle_offsets`,
  plus the sizes/hot points of every exported frame and the strip dimensions.

## The checks

`cargo test` in `qa/tools/max-resources-exporter` (the numbers — see the
"The last export statistics" table above):

* the counters: 93 directories across both class roots (all `UnitType`), the
  number of `P_*` portraits, the fallback portraits and the FLC types are checked
  against the real data;
* the PNG sizes match the sprite frames, `portrait.png` — 300×240, the HUD previews
  (`preview.png` / `preview.gif`) — 128×128;
* `sprite.json` matches `D_*` (`image_base`/`image_count`/
  `turret_*`/`firing_*`/`connector_*`/`angle_offsets`) and the exported-frame
  count of each of the 92 sprite types;
* `animation.gif` is a real GIF89a (the block parse + the FLC frame count);
* a repeated export gives the same bytes and leaves no garbage.
