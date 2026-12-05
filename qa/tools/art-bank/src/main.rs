//! CLI of the art-bank tool.
//!
//! Subcommands (`hd-art-production.md`, Phases 0–2):
//!
//! * `extract` — writes the sources (`game-assets/hd/sources_x2`,
//!   `sources_x4`, `meta/`); terrain tiles and interface pictures pass through
//!   xBRZ, map-palette/index quantization and the seam lock, everything else is
//!   the exact nearest upscale (`--tile-mode` selects the tile pipeline);
//! * `preview` — exports the RGBA preview of every unit frame for an external AI
//!   experiment (the only picture a sprite upscaler is allowed to see), flattened
//!   onto opaque magenta by default so a three-channel model does not read the
//!   transparent area as black;
//! * `preview-tiles` — exports the terrain tiles as per-texture singles and
//!   `3 × 3` context sheets plus a manifest (the Phase 2 AI input);
//! * `sprites` — writes candidate ×2/×4 body-frame index maps for one
//!   `--sprite-mode` (`identity | xbrz | epx | scalefx | hqx`) into a scratch
//!   directory, so `render` and `stability` can compare the algorithmic
//!   upscalers without touching the bank;
//! * `quantize` — maps an external AI sprite picture back to the source frame's
//!   index set with the original silhouette as coverage (error diffusion off by
//!   default);
//! * `quantize-tiles` — cuts the centre out of AI-upscaled sheets, quantizes to
//!   the map palette and locks the seam band;
//! * `render` — renders the bank's index maps through the identity palette into
//!   RGBA PNGs (optionally flattened onto a background) for human review;
//! * `stability` — frame-to-frame palette drift of an AI-quantized sprite against
//!   the identity bank (total variation of adjacent-frame index histograms);
//! * `seams` — reports the seam drift of the bank or of a deterministic tile
//!   mode over every adjacent pair of the 24 maps;
//! * `freeze` — accepts hand-edited/AI PNGs by re-freezing `meta/sources.sha256`
//!   without re-running the generator;
//! * `encode` — stages the bank and runs `remaster-encode` over it, producing
//!   `target/remaster/*.ktx2` + `remaster-manifest.json` (mixed transport: the
//!   ×2 index maps are RGBA8 + zstd, UASTC for the other index-domain classes,
//!   ETC1S for the pictures);
//! * `check` — re-derives the sources, verifies the freeze list, the PNGs and the
//!   decoded `.ktx2` (gates G0–G3), and prints the `HdPresenter::stats`
//!   accounting including the VRAM quota gate.
//!
//! The tool prints a markdown report on stdout (the project's reports are markdown)
//! and a one-line verdict per gate; `check` exits non-zero when a hard gate fails,
//! so it can be used as a build step.

use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{Context, Result};

use art_bank::background::Background;
use art_bank::bank::{ArtBank, Asset, AssetClass, AssetSink, SCALES};
use art_bank::check::CheckSummary;
use art_bank::data::GameData;
use art_bank::encode::POLICY;
use art_bank::extract::{ExtractSummary, FreezeSummary};
use art_bank::hybrid::UiMode;
use art_bank::portraits::{self, PortraitSummary};
use art_bank::quantize::{PreviewSummary, QuantizeSummary};
use art_bank::render::RenderSummary;
use art_bank::sheets::{self, TileInputMode, TilePreviewSummary, TileQuantizeSummary};
use art_bank::sprites::{self, SpriteMode};
use art_bank::stability::{self, PairDrift, ResourceStability, StabilitySummary};
use art_bank::tile_scale::{self, SeamSource, TileMode};
use art_bank::ui::{
    self, PreviewSummary as UiPreviewSummary, QuantizeSummary as UiQuantizeSummary,
};
use art_bank::{bank, check, encode, extract, quantize, render};

// The `main` body is split by concern into private child modules (HR-2.2); the
// handlers stay behind `crate::commands`, so the binary's behaviour and its
// report text are unchanged. A `#[path]` is needed because a crate root resolves
// a plain `mod` against `src/`, not against `src/main/`.
#[path = "main/args.rs"]
mod args;
#[path = "main/commands.rs"]
mod commands;
#[path = "main/print_check.rs"]
mod print_check;
#[path = "main/print_preview.rs"]
mod print_preview;
#[path = "main/print_sources.rs"]
mod print_sources;
#[path = "main/print_stability.rs"]
mod print_stability;

use self::commands::{
    check_command, encode_command, extract_command, freeze_command, portraits_command,
    preview_command, preview_tiles_command, preview_ui_command, quantize_command,
    quantize_tiles_command, quantize_ui_command, render_command, seams_command, sprites_command,
    stability_command,
};

fn main() -> Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();

    match arguments.first().map(String::as_str) {
        Some("extract") => extract_command(&arguments),
        Some("preview") => preview_command(&arguments),
        Some("preview-ui") => preview_ui_command(&arguments),
        Some("preview-tiles") => preview_tiles_command(&arguments),
        Some("portraits") => portraits_command(&arguments),
        Some("sprites") => sprites_command(&arguments),
        Some("quantize") => quantize_command(&arguments),
        Some("quantize-ui") => quantize_ui_command(&arguments),
        Some("quantize-tiles") => quantize_tiles_command(&arguments),
        Some("render") => render_command(&arguments),
        Some("seams") => seams_command(&arguments),
        Some("stability") => stability_command(&arguments),
        Some("freeze") => freeze_command(&arguments),
        Some("encode") => encode_command(&arguments),
        Some("check") => check_command(&arguments),
        Some("help" | "-h" | "--help") | None => {
            usage();

            Ok(())
        }
        Some(other) => {
            usage();
            anyhow::bail!("unknown subcommand: {other}")
        }
    }
}

fn usage() {
    println!(
        "art-bank — HD art bank for the remaster (xBRZ bank, seams, external AI)\n\
         \n\
         usage: art-bank <command> [--root DIR] [--scales 2,4]\n\
         \x20      art-bank preview  [--out DIR] [--background MAGENTA|NONE]\n\
         \x20                            [--only PATTERN]...\n\
         \x20      art-bank preview-ui [--out DIR] [--background MAGENTA|NONE]\n\
         \x20                            [--only PATTERN]...\n\
         \x20      art-bank preview-tiles [--out DIR] [--grid N] [--world WORLD]\n\
         \x20      art-bank portraits [--out DIR]\n\
         \x20      art-bank sprites  [--sprite-mode M] [--out DIR] [--only PATTERN]...\n\
         \x20      art-bank quantize [--in DIR] [--out DIR] [--error-diffusion]\n\
         \x20      art-bank quantize-ui --in DIR [--out DIR]\n\
         \x20      art-bank quantize-tiles --in DIR [--out DIR] [--mode sheets|singles]\n\
         \x20                            [--manifest FILE]\n\
         \x20      art-bank render   [--in DIR] [--out DIR] [--only PATTERN]...\n\
         \x20                            [--background MAGENTA|NONE]\n\
         \x20      art-bank stability --in DIR [--reference DIR] [--only PATTERN]...\n\
         \x20                            [--factor N] [--floor F]\n\
         \x20      art-bank seams    [--mode bank|identity|xbrz|xbrz-locked|sheet|sheet-locked]\n\
         \x20      art-bank freeze\n\
         \x20      art-bank encode   [--out DIR] [--verify]\n\
         \x20      art-bank check    [--strict]\n\
         \n\
         commands:\n\
         \x20 extract  write game-assets/hd/sources_x<S>/*.png (xBRZ + map-palette\n\
         \x20          quantization + seam lock for tiles, xBRZ + index quantization for\n\
         \x20          unit body frames (the Phase 4 default), hybrid interface pictures\n\
         \x20          (the Phase 5 owner decision: large ones from the accepted AI x4\n\
         \x20          artifact, small ones from xBRZ), nearest for shadows/fonts/ui\n\
         \x20          slots) plus meta/recipe.json and the freeze list\n\
         \x20          meta/sources.sha256\n\
         \x20 preview  export the RGBA preview of every unit frame for an external AI:\n\
         \x20          <out>/sources_x<S>/<tag>.png (default target/ai-preview); the\n\
         \x20          default background is opaque MAGENTA, so a 3-channel model does\n\
         \x20          not read the transparent area as black; --background NONE keeps\n\
         \x20          the straight RGBA export\n\
         \x20 preview-ui  export every MAX.RES interface picture (536) at its source\n\
         \x20          size as identity RGBA flattened onto MAGENTA (default\n\
         \x20          target/ai-ui/sources_x<S>), file name = target chrome_* tag\n\
         \x20 portraits  export the unit-portrait identity catalog (P_* static\n\
         \x20          portraits + all FLC frames, FRAMEPIC window palette) with a\n\
         \x20          manifest of the unit_portrait_* tags (separate from the bank)\n\
         \x20 preview-tiles  export per-texture tile singles and 3x3 context sheets for\n\
         \x20          an external AI plus manifest.json (default target/ai-tiles)\n\
         \x20 quantize map AI pictures under --in back to the source frame's index set\n\
         \x20          (coverage = exact nearest of the original; error diffusion off)\n\
         \x20 quantize-ui  map external AI UI pictures back to the picture's own\n\
         \x20          palette with the original coverage mask (default\n\
         \x20          target/art-bank-ui-quantized + ui-quantize-report.json)\n\
         \x20 sprites  write candidate xS index maps of the selected unit body frames\n\
         \x20          for one --sprite-mode (default target/art-bank-sprites); the bank\n\
         \x20          is not touched, and render/stability read the directory\n\
         \x20 quantize-tiles  cut the centre out of AI-upscaled sheets (or accept AI\n\
         \x20          singles), quantize to the map palette and lock the seam band\n\
         \x20 render   render the bank's index maps (R = palette index, A = coverage)\n\
         \x20          through the identity palette at full brightness into RGBA PNGs,\n\
         \x20          so a human can look at a bank/quantize result; --only keeps a\n\
         \x20          subset by tag substring, --background flattens the preview\n\
         \x20 stability  frame-to-frame palette drift of an AI-quantized sprite against\n\
         \x20          the identity bank: total variation of the adjacent-frame index\n\
         \x20          histograms, gated at --factor x the bank's own drift\n\
         \x20 seams    report the seam drift of the bank or of a deterministic tile mode\n\
         \x20          (adjacent tile pairs of all 24 maps, outer 1-2 px)\n\
         \x20 freeze   re-freeze meta/sources.sha256 over the PNGs on disk (accepting a\n\
         \x20          hand edit or an AI quantization) without re-running the generator\n\
         \x20 encode   stage the bank and encode it with remaster-encode:\n\
         \x20          target/remaster/*.ktx2 + remaster-manifest.json\n\
         \x20          ({POLICY})\n\
         \x20 check    re-derive the sources, verify the freeze list, the PNGs and the\n\
         \x20          decoded .ktx2 (gates G0/G1/G2/G2 tiles/G2'/G3/G5), replay\n\
         \x20          extract --scales 4 against the freeze list, and print the HdStats\n\
         \x20          accounting and the VRAM quota gate\n\
         \n\
         options:\n\
         \x20 --root DIR      repository root with origins/max-original/MAX.RES\n\
         \x20                 (default: searched upwards from the CWD)\n\
         \x20 --scales LIST   presentation scales, comma separated (default 2,4)\n\
         \x20 --tile-mode M   extract: identity | xbrz | xbrz-locked | sheet | sheet-locked\n\
         \x20                 (default xbrz-locked: xBRZ + map palette + seam lock)\n\
         \x20 --sprite-mode M extract/sprites: identity | xbrz | epx | scalefx | hqx\n\
         \x20                 (default xbrz: the accepted Phase 4 bank; identity is the\n\
         \x20                 exact xS nearest reference, epx/scalefx/hqx are candidates)\n\
         \x20 --ui-mode M     extract: xbrz | hybrid (default: the mode recorded in\n\
         \x20                 meta/recipe.json, so a plain extract rebuilds the accepted\n\
         \x20                 bank; `hybrid` = 81 large pictures from the accepted AI x4\n\
         \x20                 artifact in target/ai-ui/quantized/sources_x4, 455 small\n\
         \x20                 from xBRZ)\n\
         \x20 --in DIR        quantize/quantize-ui/quantize-tiles/stability: AI output\n\
         \x20                 directory\n\
         \x20 --out DIR       preview/preview-tiles/quantize/quantize-tiles/encode output\n\
         \x20 --grid N        preview-tiles: context grid, odd and at least 3 (default 3)\n\
         \x20 --world W       preview-tiles: only one planet (default: all 24)\n\
         \x20 --mode M        quantize-tiles: sheets | singles\n\
         \x20                 seams: bank | identity | xbrz | xbrz-locked | sheet | sheet-locked\n\
         \x20 --manifest FILE quantize-tiles: preview manifest (default <in>/manifest.json)\n\
         \x20 --background B  preview/render: MAGENTA | NONE (preview default MAGENTA,\n\
         \x20                 render default NONE)\n\
         \x20 --only PATTERN  preview/render/stability: keep tags containing PATTERN\n\
         \x20                 (repeatable, case-insensitive; e.g. --only unit_sprite_BOMBER)\n\
         \x20 --reference DIR stability: identity reference (default the bank's\n\
         \x20                 sources_x<S>)\n\
         \x20 --factor N      stability: accepted AI drift as a multiple of the identity\n\
         \x20                 drift (default {STABILITY_FACTOR})\n\
         \x20 --floor F       stability: absolute total-variation tolerance added to the\n\
         \x20                 scaled baseline (default {STABILITY_FLOOR})\n\
         \x20 --error-diffusion  quantize: enable Floyd-Steinberg (off by default)\n\
         \x20 --verify        encode: re-encode every file in-process and compare\n\
         \x20 --strict        check: also fail on picture-class (ETC1S) differences",
        STABILITY_FACTOR = stability::DEFAULT_FACTOR,
        STABILITY_FLOOR = stability::DEFAULT_FLOOR
    );
}
