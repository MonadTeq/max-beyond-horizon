# game-assets — the M.A.X. reference assets

The reference bank of the project: the images exported from the original
`MAX.RES`, the per-type resource export, the remaster art bank and the game text.
The committed content is the per-class `README.md`/`manifest.csv` pairs, `text/`,
the `hd/` art bank and the icons; the PNG exports are regenerated from the original
game data (`.gitignore`).

## The classes

| Directory | Class | What it is | In git |
|---|---|---|---|
| `units/` | units | the per-unit export: hull/turret/shot/connector sprites, shadows, `P_*` portraits and FLC animations, plus the per-tag `MAX.RES` strips and the portraits | `README.md`, `manifest.csv`; the rest is generated |
| `units/sprites/` | units | the per-tag `MAX.RES` unit/building sprite strips and `S_*` shadows | generated |
| `units/portraits/` | units | the `P_*` (300×240) and `A_*` (200×128) portrait big images | generated |
| `effects/` | effects | the 20 effect `UnitType`s (explosions, smoke, rockets/projectiles, debris): the same per-type layout as `units/` | `README.md`, `manifest.csv`; the rest is generated |
| `effects/sprites/` | effects | the effect sprite strips and their shadows | generated |
| `ui/panels/` | ui | static interface art: window chrome, panels, backgrounds, bars, counters, dialogs | generated |
| `ui/controls/` | ui | interface widgets (buttons, toggles, arrows, sliders) and the 29 cursors | generated |
| `ui/fonts/` | ui | the font class — reserved: the interface fonts are TrueType (`FONT_*` in `PATCHES.RES`), not images; see [`ui/fonts/README.md`](ui/fonts/README.md) | `README.md` |
| `misc/` | misc | non-interface misc art: `I_*` unit icons, `E_*` editor icons, the resource/deposit markers, the planet pictures, the logos | generated |
| `text/` | data | the game text/stat data (`cargo_unit_data.json`, `manual.txt`, `help.json`, …) | committed |
| `hd/` | remaster | the remaster art bank: `sources_x2/`, `sources_x4/`, `meta/`, `portraits/` — **flat by tag**, see below | `sources_x2/`, `meta/`, `portraits/`; `sources_x4/` is generated |

```text
game-assets/
├── README.md                 this file (in git)
├── game-icon.ico / game-icon.png
├── units/
│   ├── README.md             the class contract (in git)
│   ├── manifest.csv          a row per unit type (in git)
│   ├── <TAG>/                the per-type export: 73 unit/building types (generated)
│   ├── sprites/              <TAG>_<W>x<H>_<N>f.png strips + S_* shadows (generated)
│   └── portraits/            P_* / A_* portraits (generated)
├── effects/
│   ├── README.md             the class contract (in git)
│   ├── manifest.csv          a row per effect type (in git)
│   ├── <TAG>/                20 effect types (generated)
│   └── sprites/              the effect strips + shadows (generated)
├── ui/
│   ├── panels/               static interface art (generated)
│   ├── controls/             widgets and cursors (generated)
│   └── fonts/                README.md — the reserved font class (in git)
├── misc/                     icons, markers, planet pictures, logos (generated)
├── text/                     the game text/stat data (in git)
├── hd/                       the remaster bank, flat by tag (see below)
├── manifest.csv              all 1828 MAX.RES entries: kind/category/offset/size/… (generated)
└── EXPORT-REPORT.txt         the last export summary (generated)
```

The export is made by the
[`qa/tools/max-resources-viewer`](../qa/tools/max-resources-viewer/README.md) utility
(the class directories, the manifest, the report) and by the
[`qa/tools/max-resources-exporter`](../qa/tools/max-resources-exporter/README.md)
utility (the per-type `units/` and `effects/` directories).

## The interface classes: panels, controls, fonts

**`ui/panels/`** — everything that is painted but not operated: `FRAMEPIC`,
`PANELTOP`/`PANELBTM`, the full-screen menu pictures (`MAINPIC`, `STATS`,
`ENDGAME*`), the bars and counters (`BAR*`, `SMBR*`, `VERT*`, `STATNUM*`), the
side strips (`BIGSCRN*`, `BGRSCRN*`), the dialogs and their backgrounds.

**`ui/controls/`** — everything the player operates: a tag that comes in a state
pair is a widget (`_U`/`_D`, `_UP`/`_DN`, `_ON`/`_OF(F)`, `_BUP`/`_BDN`, the
disabled `_X` state, `MNUBTN*`), plus the widgets without a state sibling (the
slider `PRFSLIDE`, the zoom pointer `ZOOMPTR`, the end-turn buttons) and the 29
cursor resources (`HANDPTR`, `ARROW_*`, `PTR_*`, …). The state-pair rule is what
keeps a static picture that merely ends in `D` (`BARGOLD`) out of the class: a
widget is recognised by its sibling state, not by its name suffix.

**`ui/fonts/`** — the font class. The interface fonts of the original are TrueType
files (`FONT_1`/`FONT_2`/`FONT_5` in `PATCHES.RES`, `FONT0..6.FON` next to the
game), so the exporter writes no image here; the remaster's font sheets are
`font_FONT*` tags in the flat `hd/` bank. The directory carries a README with the
contract.

## The remaster bank `hd/` — flat by tag

The bank is deliberately **not** split into class directories: the class is
already encoded in every file name (the tag), and the `art-bank` extractor, the
`remaster-encode` KTX2 encoder and the runtime remaster loader all address the
bank by tag. A physical split of `sources_x2/` would break that contract and the
tag→file lookup, so the files stay flat and this table is the taxonomy:

| Tag prefix | Class | Where |
|---|---|---|
| `terrain_tile_*` | terrain tiles (from the `*.WRL` maps) | `hd/sources_x<S>/` |
| `unit_sprite_*` | unit/building/effect sprite frames | `hd/sources_x<S>/` |
| `unit_shadow_*` | unit/building/effect shadows | `hd/sources_x<S>/` |
| `chrome_*` | interface art (the `ui/` class: chrome, panels, widgets) | `hd/sources_x<S>/` |
| `ui_button_*`, `ui_panel_*`, `ui_background_*`, `ui_selection_*` | the AI-upscaled interface probes | `hd/sources_x<S>/` |
| `font_FONT1_*`, `font_FONT2_*`, `font_FONT5_*` | the interface font sheets (`ui/fonts` class) | `hd/sources_x<S>/` |
| `unit_portrait_*` | unit portraits (static `_x<S>` and FLC frames `_f<NNN>_x<S>`) | `hd/portraits/manifest.json` + the per-`<RES>` catalog |

The effects are `unit_sprite_*`/`unit_shadow_*` in the bank (the effect
`UnitType`s are ordinary unit types in the original data), while the reference
export splits them into `effects/`. `hd/portraits/manifest.json` records the
catalog-relative paths (`<RES>/portrait.png`, `<RES>/frames/NNN.png`) and the
target tags, so the bank rename does not change its contents.

## How to regenerate

From the repository root:

```sh
cd qa/tools/max-resources-viewer
cargo run --release -- --export \
  ../../../origins/max-original/MAX.RES \
  ../../../origins/max-original/COLOR.PAL \
  ../../../game-assets
```

`--export` works **without SDL** (headless), so a Rust toolchain suffices.
A repeated run rewrites the same PNGs byte-for-byte (a codec without time and
randomness); this is checked by the `real_res.rs` integration test.
The export summary is saved into `game-assets/export-log.txt`, the full per-entry
report — into `game-assets/EXPORT-REPORT.txt` (the ready `.exe` has no
console — the GUI subsystem, so the stdout is visible only under `cargo run` or
with a redirection).

A quick report without writing the files:

```sh
cargo run --release -- --report ../../../origins/max-original/MAX.RES
```

The per-type export:

```sh
cd qa/tools/max-resources-exporter
cargo run --release            # writes game-assets/units/ and game-assets/effects/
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

### By class

| Class | Entries | Files | What it is |
|---|---:|---:|---|
| `ui/panels` | 165 | 165 | `FRAMEPIC`, `PANELTOP/BTM`, `BLANK_*`, `ENDGAME*`, `STAT_*`, `GRID_*`, `FILES_*`, the bars and counters, … |
| `ui/controls` | 401 | 400 | the button/toggle/arrow state pairs (`*_ON`/`*_OF`, `*_U`/`*_D`), `MNUBTN*`, the slider, the end-turn buttons and the 29 cursors (`HANDPTR`, `ARROW_*`, …) |
| `units/sprites` | 144 | 144 | the 72 unit/building sprite strips + the 72 `S_*` shadows |
| `effects/sprites` | 26 | 26 | the 20 effect sprite strips + the 6 effect shadows (`S_LRGRBL`, …) |
| `units/portraits` | 105 | 105 | the `P_*` 300×240 and `A_*` 200×128 portraits |
| `misc` | 229 | 229 | the `I_*` icons, the `E_*` editor icons, the `RAWMSK*`/`FUELMK*`/… markers, the planet pictures, `CLN*LOGO`, `CH_CN*`/`CH_TM*` |

The duplicate is `PRFDNE_D` (two entries, one file).

### By format

| kind | Entries | How it is read |
|---|---|---|
| `simple` | 649 | `ImageSimpleHeader` (8 bytes) + the `COLOR.PAL` palette |
| `big` | 152 | `ImageBigHeader` (776 bytes) + RLE + an own palette |
| `sprite` | 162 | the multi-frame RLE, the frames/rows by the offset tables |
| `shadow` | 78 | `S_*`: the `{skip,count}` pairs without pixels → a mask |
| `cursor` | 29 | `Cursor_Descriptor`: the frames stacked vertically |

### The non-images (758)

| Type | Count | Examples |
|---|---|---|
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
ui/panels/FRAMEPIC_640x480_ownpal.png
ui/panels/PANELTOP_171x239.png
ui/controls/BUILD_ON_38x21.png
units/sprites/TANK_44x45_24f.png
units/sprites/S_TANK_49x53_24f_mask.png
effects/sprites/AIREXPLD_11x14_14f.png
units/portraits/P_TANK_300x240_ownpal.png
misc/SNOW_PIC_128x128_ownpal.png
misc/HANDPTR_18x18.png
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

## The checks

* 1828/1828 entries get a `kind` and a class;
* the known tags: `FRAMEPIC → ui/panels/big 640×480`, `TANK → units/sprites/sprite
  24 frames`, `S_TANK → units/sprites/shadow`, `AIREXPLD → effects/sprites/sprite`,
  `P_TANK → units/portraits/big 300×240`, `HANDPTR → ui/controls/cursor 18×18`,
  `SNOW_PIC → misc/big 128×128`, `TANK1 → wav-ref`, `FONT_1 → ttf`;
* the class counters: 165 panels, 401 controls, 144 unit sprites, 26 effect
  sprites, 105 portraits, 229 misc;
* a repeated export of the selected ones (`TANK`/`FRAMEPIC`/`SNOW_PIC`) gives the same bytes.

See `qa/tools/max-resources-viewer/tests/real_res.rs`.
