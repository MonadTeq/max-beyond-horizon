# max-brh-assets — the M.A.X. resource images

The directory contains **only** `README.md`: the PNGs themselves are regenerated from
`max-original/MAX.RES` and are not committed to git (see `.gitignore`,
`max-brh-assets/images/`). The manifest and the report are generated too.

## What lies here

```
max-brh-assets/
├── README.md
└── images/                     # generated, not in git
    ├── ui/                     # 536 files: the window background, panels, buttons, fields
    ├── sprites/units/          # 170 files: units/buildings/effects + shadows
    ├── misc/                   # 363 files: icons, portraits, markers, cursors
    ├── manifest.csv            # all 1828 entries: kind/category/offset/size/…
    └── EXPORT-REPORT.txt       # the last export summary
```

The export is made by the
[`max-brh-qa-tools/max-resources-viewer`](../qa/tools/max-resources-viewer/README.md) utility.

## How to regenerate

From the repository root:

```sh
cd qa/tools/max-resources-viewer
cargo run --release -- --export \
  ../../../origins/max-original/MAX.RES \
  ../../../origins/max-original/COLOR.PAL \
  ../../../max-brh-assets
```

`--export` works **without SDL** (headless), so a Rust toolchain suffices.
A repeated run rewrites the same PNGs byte-for-byte (a codec without time and
randomness); this is checked by the `real_res.rs` integration test.
The export summary is saved into `<OUT_ROOT>/export-log.txt`, the full per-entry
report — into `<OUT_ROOT>/images/EXPORT-REPORT.txt` (the ready `.exe` has no
console — the GUI subsystem, so the stdout is visible only under `cargo run` or
with a redirection).

A quick report without writing the files:

```sh
cargo run --release -- --report ../../../origins/max-original/MAX.RES
```

## The real MAX.RES statistics (2026-11-15)

| Metric | Value |
|---|---:|
| The total entries in the table | **1828** |
| The unique tags | 1827 (`PRFDNE_D` occurs twice) |
| The images (entries) | **1070** |
| The written PNGs (unique paths) | **1069** |
| The non-images | **758** |
| The PNG volume | ≈ 10.1 MB |

### By category

| Category | Entries | Files | What it is |
|---|---:|---:|---|
| `ui` | 537 | 536 | `FRAMEPIC`, `PANELTOP/BTM`, `MNUBTN*`, `BLANK_*`, `ENDGAME*`, `STAT_*`, `GRID_*`, `FILES_*`, … |
| `sprites/units` | 170 | 170 | the 92 `COMMTWR`…`WALDO` sprites + the 78 `S_*` shadows |
| `misc` | 363 | 363 | the `I_*` icons (70 sprite + 19 simple), the `P_*`/`A_*` portraits, the `RAWMSK*`/`FUELMK*`/`GOLDMK*`/`SMRWMK*`/`SMFLMK*`/`SMGDMK*` markers, `SNOW_PIC`/`CRTR_PIC`/`GREN_PIC`/`DSRT_PIC`/`STAR_PIC`, `CLN*LOGO`, `CH_CN*`/`CH_TM*`, the 29 cursors, `E_DEPOT`/`E_DOCK`/`E_HANGAR` |

### By format

| kind | Entries | How it is read |
|---|---:|---|
| `simple` | 649 | `ImageSimpleHeader` (8 bytes) + the `COLOR.PAL` palette |
| `big` | 152 | `ImageBigHeader` (776 bytes) + RLE + an own palette |
| `sprite` | 162 | the multi-frame RLE, the frames/rows by the offset tables |
| `shadow` | 78 | `S_*`: the `{skip,count}` pairs without pixels → a mask |
| `cursor` | 29 | `Cursor_Descriptor`: the frames stacked vertically |

### The non-images (758)

| Type | Count | Examples |
|---|---:|---|
| `wav-ref` | 607 | `TANK1` → `tank1.spw`, `KBUY0` → `kbuy0.spw` |
| `flc-ref` | 71 | `F_TANK` → `tank03.flc` |
| `wrl-ref` | 24 | `SNOW_1` → `snow_1.wrl`, `DESERT_6` → `desert_6.wrl` |
| `msc-ref` | 16 | `MAIN_MSC` → `main_msc.msc` |
| `mve-ref` | 3 | `INTROFLC` → `maxint.mve` |
| `script` | 3 | `ATTRIBS`, `SOUNDVOL`, `CLANATRB` (the `;`/`[` text) |
| `text` | 2 | `HELP_ENG`, `TIPS` |
| `data` | 32 | `D_*` (8/24-byte binary tables) |

`FONT_1`/`FONT_2`/`FONT_5` (TrueType) lie not in `MAX.RES`, but in
`assets/PATCHES.RES`; the classifier and the editor also understand them (`ttf`).
The TTF/WAV/maps/scripts are **not exported** — only listed in
`manifest.csv` and the report.

## The name format and the layout

`<TAG>_<W>x<H>[_<N>f][_ownpal|_mask].png`

* `WxH` — the first frame (for simple/big — the whole picture);
* `_Nf` — the frame count; the frames lie in a **horizontal strip**;
* `_ownpal` — a big image with an own palette (otherwise `COLOR.PAL`);
* `_mask` — an `S_*` shadow.

Examples:

```
images/ui/FRAMEPIC_640x480_ownpal.png
images/ui/PANELTOP_171x239.png
images/sprites/units/TANK_44x45_24f.png
images/sprites/units/S_TANK_49x53_24f_mask.png
images/misc/P_TANK_300x240_ownpal.png
images/misc/HANDPTR_18x18.png
```

### How the pixels are drawn

* `simple`, `sprite`, `cursor` → `COLOR.PAL`; the components are already multiplied by 4
  (`6 bit → 8 bit`, as in the SDL port);
* `big` → the header's 768-byte palette (8-bit components);
* the `transparent` index (simple/big/cursor) → **alpha 0**;
* the sprite's structural transparency (the skipped RLE pixels) → alpha 0;
* a shadow → black `(0,0,0)` with the alpha **160** on a transparent background;
* the fully opaque frames are written as RGB (an indexed/truecolor PNG),
  the frames with transparency — as RGBA (color type 6). Both variants are read
  by the standard viewers.

### The frame strip

The frames are aligned by the hot point (`hot_x/hot_y`), so the animation does not
"jump". The frame cell is extended by `anchor - hot` if the hot point
is negative (`BLDEXPLD`: `hotx = -13`). The strip width/height — the cell sum and
the height maximum; the details — in `src/render.rs`.

## The categories: the rules

* `sprites/units` — `S_*` (the shadows) and the 92 `model::UNIT_SPRITES` names
  (`COMMTWR`…`WALDO`, incl. the explosions/rockets/mines). `RADAR`, `GUNTURRT` etc. —
  these are building sprites, so they are here, not in `ui`.
* `misc` — the cursors, `I_*`, `P_*`, `A_*`, `E_*`, the markers, the planet pictures,
  `CLN*LOGO`, `CH_CN*`/`CH_TM*`, `ILOGO`.
* `ui` — all the other images (the window chrome, panels, buttons, fields,
  counters, `SI_*`/`EI_*` etc.).

## The checks

* 1828/1828 entries get a `kind` and a category;
* the known tags: `FRAMEPIC → ui/big 640×480`, `TANK → sprites/units/sprite
  24 frames`, `S_TANK → sprites/units/shadow`, `HANDPTR → misc/cursor 18×18`,
  `SNOW_PIC → misc/big 128×128`, `TANK1 → wav-ref`, `FONT_1 → ttf`;
* a repeated export of the selected ones (`TANK`/`FRAMEPIC`/`SNOW_PIC`) gives the same bytes.

See `qa/tools/max-resources-viewer/tests/real_res.rs`.
