# max-brh-assets/units — the per-unit M.A.X. resources

The "one directory per unit type" export: the hull sprites, the turret, the shot,
the connectors, the shadow, the `P_*` portrait and the FLC animation — everything the game takes for
a specific type through `SC_UNITS` (`sprite` / `shadow` / `portrait` / `data` /
`flics_animation`).

```text
max-brh-assets/units/
├── README.md            this file (in git)
├── manifest.csv         a row per type: tags, frames, the portrait, FLC (in git)
├── TANK/
│   ├── sprites/       frame_XXX.png (the hull), sheet.png (the strip), sprite.json
│   ├── turret/        the turret frames (if any)
│   ├── firing/        the shot frames (if any)
│   ├── connectors/    the connector frames (if any)
│   ├── shadow/        the S_* shadow frames
│   ├── portrait.png   P_* 300×240 (the window palette) or a fallback
│   ├── animation/     frame_000.png…, animation.gif, a copy of the .FLC
│   └── unit.json      the type/name/flags/sources/sizes/animation
├── MININGST/
└── …                  the 93 directories in total (all UnitType)
```

The `<TAG>/` directories are the export itself: they are not committed to git
(`.gitignore` → `max-brh-assets/units/*/`), because they are regenerated from the game
data.

## How to regenerate

From the repository root:

```sh
cd qa/tools/max-resources-exporter
cargo run --release
```

The default paths are relative to the tool directory (three levels below the repository root)
(`../../../origins/max-original/MAX.RES`, `../../../origins/max-original/COLOR.PAL`,
`../../../origins/max-original/*.FLC`,
`../../../game-client/crates/max_app/data/cargo_unit_data.json`,
`../../../origins/max-cpp-port/assets/PATCHES.RES` for the `SC_UNITS` cross-check, the output —
`../../../max-brh-assets/units`). Any path is overridden by a flag:

```sh
cargo run --release -- \
  --res ../../../origins/max-original/MAX.RES \
  --pal ../../../origins/max-original/COLOR.PAL \
  --flc-dir ../../../origins/max-original \
  --units ../../../game-client/crates/max_app/data/cargo_unit_data.json \
  --patches ../../../origins/max-cpp-port/assets/PATCHES.RES \
  --out ../../../max-brh-assets/units \
  --only TANK,MININGST
```

Without `--patches` the `SC_UNITS` cross-check is skipped (the mapping is still
read from `cargo_unit_data.json`). A repeated run is **idempotent**: the files
are rewritten with the same bytes, and everything extra in the unit directories (and the directories
of the types absent among the 93) is deleted — no garbage remains.

## The last export statistics

| Metric | Value |
|---|---:|
| The unit types | **93** |
| — buildings / mobile | 22 / 71 |
| The directories in `units/` | 93 |
| The PNGs total | **4131** |
| The directory volume | 35.2 MB |
| The hull frames | 975 |
| The turret frames | 118 |
| The shot frames | 224 |
| The connector frames | 188 |
| The shadow frames | 1357 |
| The `P_*` portraits (300×240) | **70** |
| The fallback portraits (a sprite frame) | 22 |
| The types without `portrait.png` at all | 1 |
| The types with an FLC animation | **70** (70 different `.FLC`) |
| The types without an animation | 23 |
| The `SC_UNITS` cross-check | ✔ 93 entries, 465 fields |

### Who has no `P_*` portrait

The service and "common" types (debris, covers, explosions, rockets, `WALDO`): in
`SC_UNITS` they have `portrait = INVALID_ID`. For them `portrait.png` is a fallback from
the sprite's first frame, scaled by an integer factor on a black background
(`unit.json` → `portrait.source = "fallback"`, `portrait.scale`).

23 type(s): `LRGRUBLE`, `SMLRUBLE`, `LRGTAPE`, `SMLTAPE`, `LRGSLAB`, `SMLSLAB`, `LRGCONES`, `SMLCONES`, `LNDEXPLD`, `AIREXPLD`, `SEAEXPLD`, `BLDEXPLD`, `HITEXPLD`, `MASTER`, `ROCKET`, `TORPEDO`, `ALNMISSL`, `ALNTBALL`, `ALNABALL`, `RKTSMOKE`, `TRPBUBLE`, `HARVSTER`, `WALDO`

Entirely without `portrait.png` (neither `P_*` nor a sprite for the fallback —
a type cut out of the game): `MASTER` — only `unit.json` in its directory.

### Who has no FLC animation

Most of them have `flics_animation = INVALID_ID` (the effects, rockets,
debris, `HARVSTER`, `WALDO`); `MASTER` has the `F_MASTER` tag, but the
resource itself (and the file) is absent from the game data. Such types have no `animation/` directory
(in `unit.json` → `animation: null`).

23 type(s): `LRGRUBLE`, `SMLRUBLE`, `LRGTAPE`, `SMLTAPE`, `LRGSLAB`, `SMLSLAB`, `LRGCONES`, `SMLCONES`, `LNDEXPLD`, `AIREXPLD`, `SEAEXPLD`, `BLDEXPLD`, `HITEXPLD`, `MASTER`, `ROCKET`, `TORPEDO`, `ALNMISSL`, `ALNTBALL`, `ALNABALL`, `RKTSMOKE`, `TRPBUBLE`, `HARVSTER`, `WALDO`

## How it works

* **The sprites** — `max_assets::sprite`, the multi-frame RLE from `MAX.RES`.
  The hull frames come by `image_base..+image_count` from `D_*`
  (`max_assets::sprite::FrameInfo`), the turret/shot/connectors — by
  `turret_image_base`/`firing_image_base`/`connector_image_base` from the same
  `D_*`. The pixels — the `COLOR.PAL` indices (6-bit → ×4), the skipped RLE pixels
  are transparent.
* **The strip** `sprites/sheet.png` — the horizontal hull-frame layout by the
  hot point, as in `max-brh-assets/README.md` §"The frame strip" (for
  `INFANTRY`/`COMMANDO` it is up to ~25 000 px wide: 200 frames, the cell
  extends by the hot point).
* **The shadow** `S_*` — a mask: black, the alpha 160.
* **The portrait** `P_*` — a 300×240 big image; the indices are converted by the **window palette**
  (`FRAMEPIC`), like the port's `CargoMenu`/`BuildMenu`
  (`WindowManager_LoadBigImage(..., palette_from_image = false)`). The `P_*` own
  palette differs from the window palette by units in the low bits — the picture is the same.
* **The FLC** — `F_*` from `MAX.RES` is a file reference (`tank03.flc`); the frames
  are decoded by `max_assets::flic` and written as PNGs by the frame's own
  `COLOR_256` palette, `animation.gif` is assembled by its own GIF89a encoder
  (`src/gif.rs`: LZW + the per-frame local palettes), the source `.FLC` is copied
  next to it.
* **`sprite.json`** — 1:1 with `FrameInfo`: `image_base`, `image_count`,
  `turret_image_*`, `firing_image_*`, `connector_image_*`, `angle_offsets`,
  plus the sizes/hot points of every exported frame and the strip dimensions.

## The checks

`cargo test` in `qa/tools/max-resources-exporter` (the numbers — see the
"Last export statistics" table above):

* the counters: the 93 directories (all `UnitType`), the `P_*` portrait count,
  the fallback portraits and the FLC types are checked against the real data;
* the PNG sizes match the sprite frames, `portrait.png` — 300×240;
* `sprite.json` matches `D_*` (`image_base`/`image_count`/
  `turret_*`/`firing_*`/`connector_*`/`angle_offsets`) and the exported-frame
  count of each of the 92 sprite types;
* `animation.gif` is a real GIF89a (the block parse + the FLC frame count);
* a repeated export gives the same bytes and leaves no garbage.
