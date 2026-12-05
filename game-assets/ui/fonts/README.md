# game-assets/ui/fonts — the font class

The class exists to name the fonts among the interface assets; it holds **no PNG
export**, because the original fonts are not `MAX.RES` images:

* **The game text is raster.** The client draws it with the GNW raster fonts
  `FONT1`/`FONT2`/`FONT5` (`FONT1.FON`… next to `MAX.RES`, the `GnwFontId`
  tables of `max_render::text`). The per-glyph advance, the cell height and the
  `Text_TextLine` relief belong to those bitmaps.
* **The remaster font sheets live in the flat bank.** `art-bank extract` writes
  them as the tags `font_FONT1_x<S>`, `font_FONT2_x<S>`, `font_FONT5_x<S>` into
  [`../../hd/sources_x2/`](../../hd/sources_x2/) (and `sources_x4/`), one coverage
  atlas per font and scale (`qa/tools/art-bank/src/fonts.rs`, the R6 contract of
  `docs/development/remaster-hd.md`). The bank is deliberately flat by tag — see
  the taxonomy in [`../../README.md`](../../README.md#the-remaster-bank-hd--flat-by-tag).
* **`MAX.RES`/`PATCHES.RES` fonts are not images.** `FONT_1`/`FONT_2`/`FONT_5`
  are TrueType records of `PATCHES.RES`: the classifier reports them as
  `ttf` non-images, lists them in `game-assets/manifest.csv` and exports no PNG.

So `ui/fonts/` is a documented class with no files of its own; the font art is
addressable through the `font_FONT*` tags of the `hd/` bank.
