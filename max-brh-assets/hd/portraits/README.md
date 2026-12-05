# portraits — the unit-portrait directory (the identity previews for the manual remaster)

A separate directory **outside the HD bank**: the portraits are not encoded, not frozen and not
wired to the client. The owner remasters them personally; here lies the source
picture in full color and the fixed tag contract, under which the
substitution will be laid later.

```
max-brh-assets/hd/portraits/
├── README.md                  this file (the contract)
├── manifest.json              RES → the tags, the sizes, SHA-256 (generated)
├── TANK/
│   ├── portrait.png           the static P_* portrait (300×240)
│   └── frames/000.png …       the FLC-animation frames (128×128)
├── BOMBER/…
└── …
```

## The tag contract

| class | tag | an example |
|---|---|---|
| the static portrait | `unit_portrait_<RES>_x<S>` | `unit_portrait_TANK_x2` |
| an FLC-animation frame | `unit_portrait_<RES>_f<NNN>_x<S>` | `unit_portrait_TANK_f007_x4` |

* `<RES>` — the `SC_UNITS` entry token (matching the body resource for 92 of the 93 types;
  `MASTER` has no body resource). It is the folder key and the first part of every tag.
* `<S>` — the presentation scale: `2` or `4` (the same multiples as the bank's
  `chrome_<RES>_x<S>`/`unit_sprite_*_x<S>`). The directory files are at the **source
  resolution** (scale 1, identity); the manifest lists the target tags for
  `S = 2` and `S = 4`.
* `<NNN>` — the zero-based FLC frame number, three digits: `000`, `001`, …; the frame order
  matches `Flic::decode_all` (`max_assets::flic`), i.e. the playback order of
  `WINDOW_CORNER_FLIC`.

The sources: the static portrait — the `P_*` `BigImage` from `MAX.RES`; the frames — the
`F_*` entry whose body is the ASCIIZ name of a `*.FLC` file next to `MAX.RES`.

## The palette and the representation

The pixels in the directory are **RGBA, full brightness**: the indices are expanded by the window
palette `FRAMEPIC` (the game's system palette), the alpha `255`. That is exactly what the
player sees: the original draws `P_*` with `palette_from_image = false`, and the FLC — with
`load_flic_palette = 0`. Therefore:

* the `P_*` own palette is **not** applied (in it `P_TANK`'s index 19 —
  a magenta, unused in the game);
* the FLC palette chunks are **not** applied (the animation runs through the window palette);
* the portraits have no transparency: `A = 255` on all the texels (a portrait is drawn on
  a black window and covers it entirely).

## The composition (the original data)

| what | the count |
|---|---:|
| the units with a portrait/animation | 70 |
| the static `P_*` (300×240) | 70 |
| the FLC animations (`F_*` → `*.FLC`, 128×128) | 70 |
| the FLC frames total | 1085 |
| the animated FLCs (more than one frame) | 35 |

`P_MASTER` and `F_MASTER` are absent from `MAX.RES` (like the sprites' `MASTER`/`S_MASTER`),
so `MASTER` does not get into the directory. The other 22 `SC_UNITS` entries
are not units (debris, mines, rockets, effects) and have no portraits.
The full skip list with the reasons — in `manifest.json` (`missing`).

## How to regenerate

From `qa/tools/art-bank` (the `origins/max-original/MAX.RES` and `*.FLC` are needed):

```sh
cargo run --release -- portraits
```

The command rewrites the PNGs and `manifest.json`, first deleting the old PNGs (so a
changed frame count leaves no tail). `--out DIR` changes the directory.

## How to substitute (when the owner remasters)

1. Draw a picture at **any** size that is a multiple of the source and put it
   under the same name (`<RES>/portrait.png`, `<RES>/frames/<NNN>.png`).
2. When encoding, use the tag from `manifest.json` for the needed `S`:
   `unit_portrait_<RES>_x<S>` / `unit_portrait_<RES>_f<NNN>_x<S>`.
3. The wiring itself (the menu/HUD loader, `max_assets::remaster`,
   the `encode` encoding) is **not done** and is not part of this stage — the directory
   is a scaffold. The tag contract is stable: the substitution is tag-compatible,
   no name changes are needed.

Important: the static portrait and the FLC animation are **different** pictures of one unit
(300×240 and 128×128); the tag tells them apart by the `_f<NNN>` suffix. The in-game HUD portrait —
exactly the FLC (the `WINDOW_CORNER_FLIC` panel), and `P_*` — the build-menu/main
menu portrait.
