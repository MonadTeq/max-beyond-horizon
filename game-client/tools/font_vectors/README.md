# `font_vectors` — reference renders of the GNW fonts

The tool cross-checks the two text-rendering paths of M.A.X.:

1. **C++ port** (`origins/max-cpp-port/src/text.cpp`): FreeType loads the TTF resources
   `FONT_1`/`FONT_2`/`FONT_5` from `PATCHES.RES` (`Text_LoadFontTTF`), renders
   with `FT_LOAD_DEFAULT | FT_LOAD_NO_BITMAP` + `FT_RENDER_MODE_MONO` and lays
   glyphs out as `Text_BlitTTF` (`ascender`, `ulx`, `uly`, `advance`).
2. **Original game**: the raster `.FON` files (`FONT1.FON`/`FONT2.FON`/
   `FONT5.FON` next to `MAX.RES`) — the very bitmaps GNW drew.

For ASCII both paths produce **byte-identical** bitmaps of the strings `M.A.X.`,
`Hits 15/15`, `End Turn`, `SURVEY STATUS COLORS`, `044-034` for all three
fonts. Therefore `max_render::text::gnw` uses the `.FON` (the original source),
and `render.txt` serves as the reference for the test
`text::gnw::tests::rendering_matches_the_cpp_reference_bitmaps`.

## Run

```sh
docker run --rm -v "D:/dev/max-port-debug:/src" \
    -w /src/game-client/tools/font_vectors rust:1.94.0-bookworm bash run.sh
```

Results are written to `build/font-vectors/` (not committed):

| File | What it is |
|---|---|
| `vectors.txt` | per-ASCII-character metrics: `adv` and `fon_w` from TTF/`.FON`, `ft_w/ft_h/ulx/uly` from FreeType, the bitmap-match flag |
| `render.txt` | ASCII art of the reference renders (`#` = ink) — read by the unit test |
| `fontN-M-ttf.bmp`, `fontN-M-fon.bmp` | BMPs of the same strings; the files match byte-for-byte for all samples |

`vectors.txt` and `render.txt` live in this folder as committed vectors; the
BMPs and the built binary — only in `build/`.

## Metrics

| Font | Height (`Text_GetHeight`) | FreeType `ascender` | `advance = width` match |
|---|---|---|---|
| `GNW_TEXT_FONT_1` (`FONT1.FON`) | 16 | 13 | 91 of 95; `,`/`@`/`Z`/`}` differ by 1 px |
| `GNW_TEXT_FONT_2` (`FONT2.FON`) | 9 | 7 | all 95 (caps-only font) |
| `GNW_TEXT_FONT_5` (`FONT5.FON`) | 10 | 8 | all 95 |

Lines in `Text_TextLine`/`Text_TextBox` are spaced `height + 1`; the shadow and
outline go right-down from every «ink» pixel.

## `.FON` format (GNW)

```text
+0x000  u32 version (0x00000100)
+0x004  u32 height (16 / 9 / 10)
+0x008  u32 0
+0x00C  u8[16] signature/reserved
+0x01C  255 × { u32 width; u32 offset }   glyphs of characters 1…255
+0x81C  bitmaps: rows of ceil(width/8) bytes, MSB-first, 1 = ink
```

Character 0 is empty (width 0, takes the first `height` bytes of the bitmap
area), so the first `offset` equals `height`. The decoder is
`max_render::text::gnw::GnwFont::decode`; the font files live in
`game-client/crates/max_render/data/`.
