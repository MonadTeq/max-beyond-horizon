# GNW font data

Three files — the original M.A.X. bitmap fonts, copied from
`origins/max-original/` unchanged:

| File here | Original | GNW constant | Height |
|---|---|---|---|
| `gnw_font_1.fnt` | `FONT1.FON` | `GNW_TEXT_FONT_1` | 16 px |
| `gnw_font_2.fnt` | `FONT2.FON` | `GNW_TEXT_FONT_2` | 9 px (uppercase only) |
| `gnw_font_5.fnt` | `FONT5.FON` | `GNW_TEXT_FONT_5` | 10 px |

The format is dissected in `game-client/tools/font_vectors/README.md`; the decoder —
`max_render::text::gnw::GnwFont::decode`. The
`embedded_fonts_match_the_original_files` test compares the compiled-in copies with
the game files when they are nearby, and `rendering_matches_the_cpp_reference_bitmaps`
— with the C++/FreeType benchmark.

The files are game data (M.A.X. © 1996 Interplay Productions), not covered by
the client license (GPL-3.0-or-later); they sit in the repository only for 1:1-compatible
text rendering, like the other extracted game tables.
