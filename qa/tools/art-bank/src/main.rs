//! CLI of the art-bank tool.
//!
//! Subcommands (`hd-art-production.md`, Phases 0–2):
//!
//! * `extract` — writes the sources (`max-brh-assets/hd/sources_x2`,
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

/// A bank of more than this many bytes needs a size policy (the plan's threshold).
const SIZE_THRESHOLD_BYTES: u64 = 300 * 1024 * 1024;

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
         \x20 extract  write max-brh-assets/hd/sources_x<S>/*.png (xBRZ + map-palette\n\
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

fn extract_command(arguments: &[String]) -> Result<()> {
    let root = bank::find_root(arguments)?;
    let scales = scales(arguments)?;
    let bank = ArtBank::new(&root);
    let tile_mode = option(arguments, "--tile-mode")
        .map(|value| TileMode::parse(&value))
        .transpose()?
        .unwrap_or_default();
    let sprite_mode = option(arguments, "--sprite-mode")
        .map(|value| art_bank::sprites::SpriteMode::parse(&value))
        .transpose()?
        .unwrap_or_default();
    // No `--ui-mode`: rebuild the bank as it is recorded (the accepted recipe),
    // so a plain `extract --scales 4` restores the frozen hybrid bank instead of
    // silently reverting the interface to xBRZ.
    let ui_mode = option(arguments, "--ui-mode")
        .map(|value| UiMode::parse(&value))
        .transpose()?
        .unwrap_or_else(|| extract::recipe_ui_mode(&bank));
    let summary = extract::run(&bank, &scales, tile_mode, sprite_mode, ui_mode)?;

    print_extract(&bank, &summary, tile_mode, sprite_mode);

    Ok(())
}

fn preview_command(arguments: &[String]) -> Result<()> {
    let root = bank::find_root(arguments)?;
    let scales = scales(arguments)?;
    let bank = ArtBank::new(&root);
    let out = option(arguments, "--out")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join(quantize::PREVIEW_DIR));
    let background = option(arguments, "--background")
        .map(|value| Background::parse(&value))
        .transpose()?
        .unwrap_or_default();
    let only = patterns(arguments, "--only")?;

    let summary = quantize::export_preview(&bank, &out, &scales, background, &only)?;

    print_preview(&summary);

    Ok(())
}

/// `portraits`: the owner's separate portrait catalog (identity reference).
fn portraits_command(arguments: &[String]) -> Result<()> {
    let root = bank::find_root(arguments)?;
    let data = GameData::open(&root)?;
    let out = option(arguments, "--out")
        .map(PathBuf::from)
        .unwrap_or_else(|| ArtBank::new(&root).dir().join(portraits::PORTRAITS_DIR));
    let summary = portraits::export(&data, &out)?;

    print_portraits(&summary);

    Ok(())
}

/// `preview-ui`: source-size identity RGBA of every interface picture.
fn preview_ui_command(arguments: &[String]) -> Result<()> {
    let root = bank::find_root(arguments)?;
    let scales = scales(arguments)?;
    let data = GameData::open(&root)?;
    let out = option(arguments, "--out")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join(ui::PREVIEW_DIR));
    let background = option(arguments, "--background")
        .map(|value| Background::parse(&value))
        .transpose()?
        .unwrap_or_default();
    let only = patterns(arguments, "--only")?;

    let summary = ui::export_preview(&data, &out, &scales, background, &only)?;

    print_preview_ui(&summary);

    Ok(())
}

/// `quantize-ui`: maps an external AI UI picture back to the picture's palette.
fn quantize_ui_command(arguments: &[String]) -> Result<()> {
    let root = bank::find_root(arguments)?;
    let scales = scales(arguments)?;
    let data = GameData::open(&root)?;
    let input = option(arguments, "--in")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join(ui::PREVIEW_DIR).join("ai-x4"));
    let out = option(arguments, "--out")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join(ui::QUANTIZED_DIR));

    let summary = ui::quantize(&data, &input, &out, &scales)?;

    print_quantize_ui(&summary);

    Ok(())
}

fn quantize_command(arguments: &[String]) -> Result<()> {
    let root = bank::find_root(arguments)?;
    let scales = scales(arguments)?;
    let bank = ArtBank::new(&root);
    let input = option(arguments, "--in")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join(quantize::PREVIEW_DIR));
    let out = option(arguments, "--out")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join(quantize::QUANTIZED_DIR));
    let error_diffusion = arguments
        .iter()
        .any(|argument| argument == "--error-diffusion");

    let summary = quantize::quantize(&bank, &input, &out, &scales, error_diffusion)?;

    print_quantize(&summary);

    Ok(())
}

fn preview_tiles_command(arguments: &[String]) -> Result<()> {
    let root = bank::find_root(arguments)?;
    let bank = ArtBank::new(&root);
    let out = option(arguments, "--out")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join(sheets::PREVIEW_DIR));
    let grid = option(arguments, "--grid")
        .map(|value| value.parse::<u32>().context("`--grid` is not a number"))
        .transpose()?
        .unwrap_or_else(sheets::default_grid);
    let world = option(arguments, "--world");

    let summary = sheets::export(&bank, &out, grid, world.as_deref())?;

    print_preview_tiles(&summary);

    Ok(())
}

/// Default output directory of `sprites` (candidate index maps, ignored by git).
const SPRITES_DIR: &str = "target/art-bank-sprites";

/// Writes the candidate index maps of every asset into `<out>/sources_x<S>/`.
///
/// The directory is cleared of PNGs first: comparing two modes must never mix a
/// stale frame of the previous run into the new candidate.
struct PngSink {
    directory: PathBuf,
    files: usize,
    bytes: u64,
}

impl PngSink {
    fn new(directory: PathBuf) -> Result<Self> {
        if directory.is_dir() {
            for entry in std::fs::read_dir(&directory)
                .with_context(|| format!("cannot list {}", directory.display()))?
            {
                let path = entry?.path();

                if path.is_file()
                    && path
                        .extension()
                        .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
                {
                    std::fs::remove_file(&path)
                        .with_context(|| format!("cannot remove stale {}", path.display()))?;
                }
            }
        }

        std::fs::create_dir_all(&directory)
            .with_context(|| format!("cannot create {}", directory.display()))?;

        Ok(Self {
            directory,
            files: 0,
            bytes: 0,
        })
    }
}

impl AssetSink for PngSink {
    fn asset(&mut self, asset: Asset) -> Result<()> {
        let path = self.directory.join(asset.file_name());
        let bytes = art_bank::png::encode(asset.width, asset.height, &asset.rgba)?;

        std::fs::write(&path, &bytes)
            .with_context(|| format!("cannot write {}", path.display()))?;
        self.files += 1;
        self.bytes += bytes.len() as u64;

        Ok(())
    }
}

/// `sprites`: candidate index maps for one scaler, outside the bank.
fn sprites_command(arguments: &[String]) -> Result<()> {
    let root = bank::find_root(arguments)?;
    let scales = scales(arguments)?;
    let data = GameData::open(&root)?;
    let mode = option(arguments, "--sprite-mode")
        .map(|value| SpriteMode::parse(&value))
        .transpose()?
        .unwrap_or_default();
    let out = option(arguments, "--out")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join(SPRITES_DIR));
    let only = patterns(arguments, "--only")?;

    println!(
        "## art-bank sprites — candidate index maps ({}, {})",
        mode.name(),
        mode.scaler()
    );
    println!();
    println!("| scale | frames | PNG bytes | directory |");
    println!("|---|---:|---:|---|");

    for &scale in &scales {
        let directory = out.join(format!("sources_x{scale}"));
        let mut sink = PngSink::new(directory.clone())?;
        let counts = sprites::extract_selected(&data, scale, mode, &only, &mut sink)?;

        println!(
            "| x{scale} | {} | {} | `{}` |",
            counts.frames,
            sink.bytes,
            directory.display()
        );
    }

    println!();
    println!(
        "Read a candidate with `art-bank render --in <dir> --scales S --background MAGENTA` \
         or measure it with `art-bank stability --in <dir> --scales S`. The bank is not \
         touched: these files are an experiment, not a frozen source."
    );

    Ok(())
}

fn quantize_tiles_command(arguments: &[String]) -> Result<()> {
    let root = bank::find_root(arguments)?;
    let scales = scales(arguments)?;
    let bank = ArtBank::new(&root);
    let input = option(arguments, "--in")
        .map(PathBuf::from)
        .context("`quantize-tiles` needs `--in DIR` (the AI output)")?;
    let out = option(arguments, "--out")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join(sheets::QUANTIZED_DIR));
    let mode = option(arguments, "--mode")
        .map(|value| TileInputMode::parse(&value))
        .transpose()?
        .unwrap_or(TileInputMode::Sheets);
    let manifest = option(arguments, "--manifest").map(PathBuf::from);

    let summary = sheets::quantize_tiles(&bank, &input, &out, &scales, mode, manifest.as_deref())?;

    print_quantize_tiles(&summary);

    Ok(())
}

fn render_command(arguments: &[String]) -> Result<()> {
    let root = bank::find_root(arguments)?;
    let scales = scales(arguments)?;
    let bank = ArtBank::new(&root);
    let input = option(arguments, "--in").map(PathBuf::from);
    let out = option(arguments, "--out")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join(render::RENDER_DIR));
    let only = patterns(arguments, "--only")?;
    let background = option(arguments, "--background")
        .map(|value| Background::parse(&value))
        .transpose()?
        .unwrap_or(Background::None);

    let summary = render::render(&bank, input.as_deref(), &out, &scales, &only, background)?;

    print_render(&summary);

    Ok(())
}

fn seams_command(arguments: &[String]) -> Result<()> {
    let root = bank::find_root(arguments)?;
    let scales = scales(arguments)?;
    let bank = ArtBank::new(&root);
    let data = GameData::open(&root)?;
    let mode = option(arguments, "--mode").unwrap_or_else(|| "bank".to_string());
    let source = if mode == "bank" {
        SeamSource::Bank(&bank)
    } else {
        SeamSource::Mode(TileMode::parse(&mode)?)
    };

    println!("## art-bank seams — adjacent tile pairs of all 24 maps");
    println!();
    println!(
        "| scale | pairs | drift pairs | drift rows | relation pairs | relation rows | max delta | palette escapes | alpha escapes |"
    );
    println!("|---|---:|---:|---:|---:|---:|---:|---:|---:|");

    let mut failed = false;
    let mut examples = Vec::new();
    let mut pairs = 0;

    for &scale in &scales {
        let report = tile_scale::seam_report(&data, scale, source)?;

        failed |= !report.passed();
        pairs = report.pairs;

        if examples.is_empty() {
            examples = report.examples.clone();
        }

        println!(
            "| x{scale} | {} | {} | {} | {} | {} | {} | {} | {} |",
            report.pairs,
            report.drift_pairs,
            report.drift_rows,
            report.relation_pairs,
            report.relation_rows,
            report.max_delta,
            report.palette_escapes,
            report.alpha_escapes
        );
    }

    println!();

    if !examples.is_empty() {
        println!(
            "first deviating pairs: {}",
            examples
                .iter()
                .map(|pair| pair.label())
                .collect::<Vec<_>>()
                .join(", ")
        );
        println!();
    }

    println!(
        "result: **{}** — {pairs} pair(s) checked per scale, mode `{mode}`",
        if failed { "FAIL (seam drift)" } else { "PASS" }
    );

    if failed {
        std::process::exit(1);
    }

    Ok(())
}

fn stability_command(arguments: &[String]) -> Result<()> {
    let root = bank::find_root(arguments)?;
    let scales = scales(arguments)?;
    let bank = ArtBank::new(&root);
    let input = option(arguments, "--in")
        .map(PathBuf::from)
        .context("`stability` needs `--in DIR` (the AI-quantized output)")?;
    let reference = option(arguments, "--reference").map(PathBuf::from);
    let only = patterns(arguments, "--only")?;
    let factor = option(arguments, "--factor")
        .map(|value| value.parse::<f64>().context("`--factor` is not a number"))
        .transpose()?
        .unwrap_or(stability::DEFAULT_FACTOR);
    let floor = option(arguments, "--floor")
        .map(|value| value.parse::<f64>().context("`--floor` is not a number"))
        .transpose()?
        .unwrap_or(stability::DEFAULT_FLOOR);

    let summary = stability::run(
        &bank,
        &input,
        reference.as_deref(),
        &scales,
        &only,
        factor,
        floor,
    )?;

    print_stability(&summary);

    if !summary.passed() {
        std::process::exit(1);
    }

    Ok(())
}

fn freeze_command(arguments: &[String]) -> Result<()> {
    let root = bank::find_root(arguments)?;
    let scales = scales(arguments)?;
    let bank = ArtBank::new(&root);
    let summary = extract::freeze(&bank, &scales)?;

    print_freeze(&bank, &summary);

    Ok(())
}

fn encode_command(arguments: &[String]) -> Result<()> {
    let root = bank::find_root(arguments)?;
    let scales = scales(arguments)?;
    let bank = ArtBank::new(&root);
    let out = option(arguments, "--out")
        .map(PathBuf::from)
        .unwrap_or_else(|| bank.remaster());
    let verify = arguments.iter().any(|argument| argument == "--verify");

    let summary = encode::run(&bank, &out, &scales, verify)?;

    println!("## art-bank encode");
    println!();
    println!("| metric | value |");
    println!("|---|---:|");
    println!(
        "| staged PNG sources | {} ({} encoded + {} allowlisted gap) |",
        summary.staged,
        summary.staged.saturating_sub(summary.gap_tags()),
        summary.gap_tags()
    );
    println!("| manifest tags | {} |", summary.tags);
    println!(
        "| allowlisted gaps | {} pattern(s), {} tags |",
        summary.gaps.len(),
        summary.gap_tags()
    );
    println!("| `.ktx2` files | {} |", summary.files);
    println!(
        "| `.ktx2` bytes | {:.1} MiB |",
        summary.bytes as f64 / (1024.0 * 1024.0)
    );
    println!("| manifest | `{}` |", summary.manifest.display());
    println!("| manifest sha256 | `{}` |", summary.manifest_sha256);
    println!("| primary codec | per class: {POLICY} |");
    println!(
        "| determinism | {} |",
        if verify {
            "verified in-process (2x)"
        } else {
            "not self-checked (--verify off)"
        }
    );
    println!();
    println!(
        "encoder: remaster-encode (ktx-rs {}) · per-tag transport (Basis tags: both codecs) · \
         ETC1S quality {}, UASTC flags {} · {} thread",
        remaster_encode::encode::KTX_RS_VERSION,
        remaster_encode::encode::QUALITY_LEVEL,
        remaster_encode::encode::UASTC_FLAGS,
        remaster_encode::encode::THREAD_COUNT
    );
    println!();

    if summary.gaps.is_empty() {
        println!("allowlisted gaps: none");
    } else {
        println!("### Allowlisted gaps (not supplied, per-asset fallback)");
        println!();

        for gap in &summary.gaps {
            println!("- `{}` — {} tags: {}", gap.pattern, gap.tags, gap.reason);
        }
    }

    Ok(())
}

fn check_command(arguments: &[String]) -> Result<()> {
    let root = bank::find_root(arguments)?;
    let scales = scales(arguments)?;
    let bank = ArtBank::new(&root);
    let strict = arguments.iter().any(|argument| argument == "--strict");
    let summary = check::run(&bank, &scales, strict)?;

    print_check(&summary, strict);

    if !summary.passed() {
        std::process::exit(1);
    }

    Ok(())
}

/// The report of `extract`.
fn print_extract(
    bank: &ArtBank,
    summary: &ExtractSummary,
    tile_mode: TileMode,
    sprite_mode: art_bank::sprites::SpriteMode,
) {
    println!(
        "## art-bank extract — sources (xBRZ for tiles, {} interface, {} sprites, nearest \
         otherwise)",
        summary.ui_mode.name(),
        sprite_mode.name()
    );
    println!();
    println!(
        "| tile mode | {} — {} |",
        tile_mode.name(),
        tile_mode.scaler()
    );
    println!();
    println!("| sprite mode | {} |", sprite_mode.name());
    println!();
    println!("| interface mode | {} |", summary.ui_mode.name());
    println!();
    println!(
        "interface split: {} pictures — **{} large** ({} BigImage + {} SimpleImage of at least \
         {} px²), **{} small** (xBRZ)",
        summary.ui_split.pictures,
        summary.ui_split.large,
        summary.ui_split.large_big_images,
        summary.ui_split.large_simple_images,
        art_bank::hybrid::LARGE_MIN_AREA_PX2,
        summary.ui_split.small
    );
    println!();

    if summary.ui_mode == UiMode::Hybrid {
        println!(
            "large pictures: accepted AI x4 (own palette, exact nearest coverage); the x2 \
             source is that x4 picture decimated 2:1 by nearest (`{}`)",
            art_bank::hybrid::AI_DIR
        );
        println!();
    }
    println!("| class | tags | x2 MiB | x4 MiB | total MiB |");
    println!("|---|---:|---:|---:|---:|");
    for class in AssetClass::ALL {
        let totals = summary.class_totals(class);

        if totals.tags == 0 {
            continue;
        }

        let per_scale = |scale: u32| {
            summary
                .scales
                .iter()
                .find(|entry| entry.scale == scale)
                .and_then(|entry| entry.classes.get(&class))
                .map(|totals| totals.bytes)
                .unwrap_or(0) as f64
                / (1024.0 * 1024.0)
        };

        println!(
            "| {} | {} | {:.1} | {:.1} | {:.1} |",
            class.name(),
            totals.tags,
            per_scale(2),
            per_scale(4),
            totals.bytes as f64 / (1024.0 * 1024.0)
        );
    }
    println!();
    for scale in &summary.scales {
        println!(
            "x{}: {} PNG files, {:.1} MiB",
            scale.scale,
            scale.files,
            scale.bytes as f64 / (1024.0 * 1024.0)
        );
    }
    println!(
        "bank: {:.1} MiB total in {} (freeze list: {}, recipe: {})",
        summary.bytes as f64 / (1024.0 * 1024.0),
        bank.dir().display(),
        bank.meta().join(bank::SOURCES_FILE).display(),
        bank.meta().join(bank::RECIPE_FILE).display()
    );
    println!();

    if summary.bytes > SIZE_THRESHOLD_BYTES {
        println!(
            "### Size policy (bank is {:.0} MiB > {} MiB)",
            summary.bytes as f64 / (1024.0 * 1024.0),
            SIZE_THRESHOLD_BYTES / (1024 * 1024)
        );
        println!();
        println!(
            "Commit `sources_x2` only; regenerate `sources_x4` on demand with \
             `art-bank extract --scales 4` (plus `encode --scales 4`). One command \
             reproduces it from the frozen data, so the ×4 bank is an artifact, not \
             a source."
        );
    }
}

/// The report of `portraits`.
fn print_portraits(summary: &PortraitSummary) {
    println!("## art-bank portraits — identity catalog (separate from the bank)");
    println!();
    println!(
        "| units | static P_* | FLC animations | FLC frames | PNG MiB | directory |\n\
         |---:|---:|---:|---:|---:|---|"
    );
    println!(
        "| {} | {} | {} | {} | {:.1} | `{}` |",
        summary.units,
        summary.portraits,
        summary.animations,
        summary.frames,
        summary.bytes as f64 / (1024.0 * 1024.0),
        summary.directory.display()
    );
    println!();
    println!(
        "Tag contract: `unit_portrait_<RES>_x<S>` (static) and \
         `unit_portrait_<RES>_f<NNN>_x<S>` (FLC frame), `<RES>` = SC_UNITS token, \
         `<S>` = 2 or 4. The catalog files are the source-resolution identity \
         (RGBA through the FRAMEPIC window palette, full brightness); the manifest \
         maps every RES to its tags. The client does not load these tags yet."
    );
    println!();

    if !summary.missing.is_empty() {
        println!(
            "Records with a declared picture absent from the data: **{}** ({}).",
            summary.missing.len(),
            summary.missing.join(", ")
        );
        println!();
    }
}

/// The report of `preview-ui`.
fn print_preview_ui(summary: &UiPreviewSummary) {
    println!("## art-bank preview-ui — external-AI input (interface pictures)");
    println!();
    println!("| scale | pictures | PNG bytes | background | directory |");
    println!("|---|---:|---:|---|---|");

    for (scale, count) in &summary.scales {
        println!(
            "| x{scale} | {count} | {} | {} | `{}` |",
            summary.bytes,
            summary.background.name(),
            summary
                .directory
                .join(format!("sources_x{scale}"))
                .display()
        );
    }

    println!();
    println!(
        "Each picture is the identity RGBA at its **source** size, flattened onto \
         {}, file name = target tag. Run the external upscaler over the directory, \
         then `quantize-ui --in <AI output>`.",
        summary.background.name()
    );

    if summary.filtered > 0 {
        println!();
        println!("Filtered out by `--only`: {}", summary.filtered);
    }
}

/// The report of `quantize-ui`.
fn print_quantize_ui(summary: &UiQuantizeSummary) {
    let covered = summary.covered();
    let exact = summary.exact();

    println!("## art-bank quantize-ui — AI pictures back to the picture palette");
    println!();
    println!("| scale | pictures | output bytes | directory |");
    println!("|---|---:|---:|---|");

    for (scale, count) in &summary.scales {
        println!(
            "| x{scale} | {count} | {} | `{}` |",
            summary.bytes,
            summary
                .directory
                .join(format!("sources_x{scale}"))
                .display()
        );
    }

    println!();
    println!(
        "| pictures | covered texels | exact colour | mean Δ/channel | max Δ | \
         coverage mismatches | palette escapes |"
    );
    println!("|---:|---:|---:|---:|---:|---:|---:|");
    println!(
        "| {} | {covered} | {} ({:.3} %) | {:.3} | {} | {} | {} |",
        summary.pictures.len(),
        exact,
        if covered == 0 {
            0.0
        } else {
            exact as f64 * 100.0 / covered as f64
        },
        summary.mean_delta(),
        summary.max_delta(),
        summary.coverage_mismatches(),
        summary.palette_escapes()
    );
    println!();

    let mut worst: Vec<&art_bank::chrome::UiQuantizeStats> = summary.pictures.iter().collect();
    worst.sort_by(|left, right| {
        right
            .mean_delta()
            .partial_cmp(&left.mean_delta())
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    println!("### Worst 10 by mean colour drift");
    println!();
    println!("| picture | size | exact % | mean Δ | max Δ | colours (src → result) |");
    println!("|---|---|---:|---:|---:|---:|");

    for stats in worst.into_iter().take(10) {
        println!(
            "| `{}` | {}x{} | {:.2} | {:.2} | {} | {} → {} |",
            stats.name,
            stats.width,
            stats.height,
            stats.exact_ratio() * 100.0,
            stats.mean_delta(),
            stats.max_delta,
            stats.source_indices,
            stats.result_indices
        );
    }

    println!();
    println!(
        "The quantizer is deterministic: nearest colour of the picture's own palette \
         (tie → lower index), coverage = exact nearest source alpha. Every output \
         colour is a palette entry and every cut-out stays `A = 0`, so the table \
         must read 0 mismatches / 0 escapes; the drift is the AI's colour change, \
         reported for the owner's A/B review."
    );
    println!();
    println!(
        "Per-picture report: `{}`",
        summary.directory.join(ui::REPORT_FILE).display()
    );
}

/// The report of `preview`.
fn print_preview(summary: &PreviewSummary) {
    println!("## art-bank preview — external-AI input");
    println!();
    println!("| scale | frames |");
    println!("|---|---:|");

    for (scale, frames) in &summary.scales {
        println!("| x{scale} | {frames} |");
    }

    println!();
    println!(
        "preview: {:.1} MiB in `{}` · background: {} · filtered out by --only: {}",
        summary.bytes as f64 / (1024.0 * 1024.0),
        summary.directory.display(),
        summary.background.name(),
        summary.filtered
    );
    println!();

    if summary.background == Background::Magenta {
        println!(
            "The preview is the identity palette at full brightness, flattened onto opaque \
             magenta `(255, 0, 255)`: a three-channel upscaler does not see a transparent \
             rectangle and cannot read it as black. Run the AI on these files, then \
             `art-bank quantize --in <ai-output>` — coverage still comes from the original \
             silhouette, so the fill never reaches the bank."
        );
    } else {
        println!(
            "The preview is the identity palette at full brightness with a transparent \
             background (`--background NONE`). Run the AI on these files, then \
             `art-bank quantize --in <ai-output>`."
        );
    }
}

/// The report of `quantize`.
fn print_quantize(summary: &QuantizeSummary) {
    println!("## art-bank quantize — AI picture → source index set");
    println!();
    println!("| scale | frames |");
    println!("|---|---:|");

    for (scale, frames) in &summary.scales {
        println!("| x{scale} | {frames} |");
    }

    println!();
    println!(
        "quantized: {:.1} MiB in `{}` · skipped non-sprite pictures: {} · \
         error diffusion: {}",
        summary.bytes as f64 / (1024.0 * 1024.0),
        summary.directory.display(),
        summary.skipped,
        if summary.error_diffusion {
            "on (experimental)"
        } else {
            "off"
        }
    );
    println!();
    println!(
        "Coverage is the exact nearest upscale of the original frame; every index is \
         taken from the source frame's own set. To accept the result, copy the PNGs \
         into `max-brh-assets/hd/sources_x<S>/` and run `art-bank freeze`."
    );
}

/// The report of `preview-tiles`.
fn print_preview_tiles(summary: &TilePreviewSummary) {
    println!("## art-bank preview-tiles — AI input (singles + context sheets)");
    println!();
    println!("| metric | value |");
    println!("|---|---:|");
    println!("| grid | {0}×{0} tiles |", summary.grid);
    println!("| unique textures | {} |", summary.textures);
    println!("| bank tags covered | {} |", summary.tags);
    println!(
        "| unplaced tile textures | {} (self-replicated sheet) |",
        summary.unplaced
    );
    println!(
        "| PNG bytes | {:.1} MiB |",
        summary.bytes as f64 / (1024.0 * 1024.0)
    );
    println!("| directory | `{}` |", summary.directory.display());
    println!();
    println!(
        "`{}/` holds one source-resolution sheet per texture (the centre is the target; \
         the outer ring is the real map neighbourhood); `{}/` holds the plain tiles for a \
         per-tile xBRZ comparison. `{MANIFEST}` names the centre and every tag sharing the \
         texture. Upscale the sheets `×S` keeping the names, then run \
         `art-bank quantize-tiles --in <ai-output>`.",
        sheets::SHEETS_DIR,
        sheets::SINGLES_DIR,
        MANIFEST = sheets::MANIFEST_FILE
    );
}

/// The report of `quantize-tiles`.
fn print_quantize_tiles(summary: &TileQuantizeSummary) {
    println!("## art-bank quantize-tiles — AI sheet → map-palette tile");
    println!();
    println!("| scale | tags |");
    println!("|---|---:|");

    for (scale, tags) in &summary.scales {
        println!("| x{scale} | {tags} |");
    }

    println!();
    println!(
        "quantized: {:.1} MiB in `{}` · pictures: {} · skipped: {} · missing: {} · \
         seam lock: {}",
        summary.bytes as f64 / (1024.0 * 1024.0),
        summary.directory.display(),
        summary.quantized,
        summary.skipped,
        summary.missing,
        if summary.seam_lock { "on" } else { "off" }
    );
    println!();
    println!(
        "Every tile was cut from the centre of its sheet, quantized to the map palette \
         (lower index on a colour tie) and seam-locked: the outer 1–2 px of every edge is \
         the exact nearest expansion of the original edge. To accept the result, copy the \
         PNGs into `max-brh-assets/hd/sources_x<S>/`, record the model in \
         `meta/recipe.json` and run `art-bank freeze`."
    );
}

/// The report of `render`.
fn print_render(summary: &RenderSummary) {
    println!("## art-bank render — RGBA preview of index maps");
    println!();
    println!("| scale | previews |");
    println!("|---|---:|");

    for (scale, previews) in &summary.scales {
        println!("| x{scale} | {previews} |");
    }

    println!();
    println!(
        "rendered: {:.1} MiB in `{}` · skipped non-sprite pictures: {} · filtered out by \
         --only: {} · background: {}",
        summary.bytes as f64 / (1024.0 * 1024.0),
        summary.directory.display(),
        summary.skipped,
        summary.filtered,
        summary.background.name()
    );
    println!();
    println!(
        "Every painted texel of an index map takes its palette colour at full alpha, so \
         `R` is no longer an index and the picture looks like the game draws it; unpainted \
         texels stay transparent. Read the bank with no `--in`, or an AI/quantized output \
         with `--in DIR`."
    );
}

/// The report of `stability`.
fn print_stability(summary: &StabilitySummary) {
    println!("## art-bank stability — frame-to-frame palette drift (AI vs identity)");
    println!();
    println!("| metric | value |");
    println!("|---|---|");
    println!("| input | `{}` |", summary.input.display());

    let references = summary
        .references
        .iter()
        .map(|(scale, path)| format!("x{scale}: `{}`", path.display()))
        .collect::<Vec<_>>()
        .join("<br>");
    println!("| reference | {references} |");
    println!("| factor | {:.2} |", summary.factor);
    println!("| floor | {:.4} |", summary.floor);
    println!();
    println!(
        "metric: total variation of the per-frame painted-index histogram \
         (0 = identical palette mix, 1 = disjoint); allowance: \
         `factor × max(identity pair, identity mean) + floor`."
    );
    println!();

    let mut per_scale: BTreeMap<u32, Vec<&ResourceStability>> = BTreeMap::new();

    for resource in &summary.resources {
        per_scale.entry(resource.scale).or_default().push(resource);
    }

    for (scale, resources) in per_scale {
        println!("### x{scale}");
        println!();
        println!(
            "| resource | frames ref/AI | pairs | identity max | identity mean | AI max | \
             AI mean | max ratio | mean ratio | colour max ref/AI | gate |"
        );
        println!("|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|");

        for resource in &resources {
            println!(
                "| {} | {}/{} | {} | {:.4} | {:.4} | {:.4} | {:.4} | {} | {} | {:.4}/{:.4} | {} |",
                resource.resource,
                resource.frames,
                resource.ai_frames,
                resource.pairs.len(),
                resource.identity_max,
                resource.identity_mean,
                resource.ai_max,
                resource.ai_mean,
                ratio_text(resource.max_ratio),
                ratio_text(resource.mean_ratio),
                resource.identity_color_max,
                resource.ai_color_max,
                if resource.passed() { "pass" } else { "FAIL" }
            );
        }

        println!();
        println!(
            "| resource | distinct indices ref | distinct indices AI | same-frame TV max | \
             same-frame TV mean |"
        );
        println!("|---|---:|---:|---:|---:|");

        for resource in &resources {
            println!(
                "| {} | {}–{} | {}–{} | {:.4} | {:.4} |",
                resource.resource,
                resource.identity_distinct_min,
                resource.identity_distinct_max,
                resource.ai_distinct_min,
                resource.ai_distinct_max,
                resource.same_frame_max,
                resource.same_frame_mean
            );
        }

        println!();
    }

    println!("### Adjacent pairs (worst AI drift first)");
    println!();
    println!("| resource | scale | pair | identity TV | AI TV | allowed | AI/identity | over |");
    println!("|---|---|---|---:|---:|---:|---:|---|");

    let mut rows: Vec<(&ResourceStability, &PairDrift)> = summary
        .resources
        .iter()
        .flat_map(|resource| resource.pairs.iter().map(move |pair| (resource, pair)))
        .collect();
    rows.sort_by(|left, right| right.1.ai.total_cmp(&left.1.ai));

    for (resource, pair) in rows.iter().take(60) {
        println!(
            "| {} | x{} | {}->{} | {:.4} | {:.4} | {:.4} | {} | {} |",
            resource.resource,
            resource.scale,
            pair.previous,
            pair.next,
            pair.identity,
            pair.ai,
            pair.allowed,
            ratio_text(pair_ratio(*pair)),
            if pair.over_limit { "yes" } else { "no" }
        );
    }

    if rows.len() > 60 {
        println!();
        println!("- … and {} more pair(s)", rows.len() - 60);
    }

    println!();

    let failures = summary.all_failures();
    let pairs: usize = summary
        .resources
        .iter()
        .map(|resource| resource.pairs.len())
        .sum();
    let over: usize = summary
        .resources
        .iter()
        .map(ResourceStability::over_limit_pairs)
        .sum();

    if failures.is_empty() {
        println!(
            "result: **PASS** — {pairs} adjacent pair(s) within {:.2}x of the identity drift \
             (floor {:.4}), {over} over the allowance",
            summary.factor, summary.floor
        );
    } else {
        println!(
            "result: **FAIL** — {} problem(s), {over} of {pairs} adjacent pair(s) over the \
             allowance",
            failures.len()
        );
        println!();

        for failure in failures.iter().take(40) {
            println!("- {failure}");
        }

        if failures.len() > 40 {
            println!("- … and {} more", failures.len() - 40);
        }
    }
}

/// A ratio as a report cell (`inf` when the baseline is zero).
fn ratio_text(value: f64) -> String {
    if value.is_finite() {
        format!("{value:.2}")
    } else {
        "inf".to_string()
    }
}

/// AI/identity ratio of one pair, with the zero-baseline case spelled out.
fn pair_ratio(pair: &PairDrift) -> f64 {
    if pair.identity > 1e-12 {
        pair.ai / pair.identity
    } else if pair.ai > 1e-12 {
        f64::INFINITY
    } else {
        1.0
    }
}

/// The report of `freeze`.
fn print_freeze(bank: &ArtBank, summary: &FreezeSummary) {
    println!("## art-bank freeze — sources accepted as they are on disk");
    println!();
    println!("| scale | files | MiB |");
    println!("|---|---:|---:|");

    for scale in &summary.scales {
        println!(
            "| x{} | {} | {:.1} |",
            scale.scale,
            scale.files,
            scale.bytes as f64 / (1024.0 * 1024.0)
        );
    }

    println!();
    println!(
        "freeze list: {} entries, `{}`",
        summary.entries,
        bank.meta().join(bank::SOURCES_FILE).display()
    );
    println!();
    println!(
        "`reproduce x4` re-derives the **deterministic** bank; an AI-replaced ×4 \
         source is not reproducible by `extract`, so record the model and weights \
         in `meta/recipe.json` when such a source is accepted."
    );
}

/// The report of `check`.
fn print_check(summary: &CheckSummary, strict: bool) {
    println!("## art-bank check — source and transport gates");
    println!();
    println!("| metric | value |");
    println!("|---|---:|");
    println!("| manifest tags | {} |", summary.manifest_tags);
    println!(
        "| manifest sha256 | `{}` |",
        summary.manifest_sha256.as_deref().unwrap_or("-")
    );
    println!(
        "| manifest bytes | {:.1} MiB |",
        summary.manifest_bytes as f64 / (1024.0 * 1024.0)
    );
    println!("| freeze-list entries | {} |", summary.freeze_entries);
    println!(
        "| allowlisted gaps | {} |",
        if summary.declared_gaps.is_empty() {
            "none".to_string()
        } else {
            summary
                .declared_gaps
                .iter()
                .map(|gap| format!("`{}` ({} tags)", gap.pattern, gap.tags))
                .collect::<Vec<_>>()
                .join(", ")
        }
    );
    println!(
        "| picture classes gated | {} |",
        if strict {
            "yes (--strict)"
        } else {
            "no (reported only)"
        }
    );
    println!(
        "| interface mode | {} — {} large ({} BigImage + {} SimpleImage >= {} px²) / {} small |",
        summary.ui_mode.name(),
        summary.ui_split.large,
        summary.ui_split.large_big_images,
        summary.ui_split.large_simple_images,
        art_bank::hybrid::LARGE_MIN_AREA_PX2,
        summary.ui_split.small
    );
    println!();

    for scale in &summary.scales {
        println!(
            "### x{} — worst-case match: {} map tiles, {} sprites, {} shadows, {} chrome, {} fonts",
            scale.scale,
            scale.stats.hd_tiles,
            scale.stats.hd_sprites,
            scale.stats.hd_shadows,
            scale.stats.hd_chrome,
            scale.stats.hd_fonts
        );
        println!();
        println!(
            "| class | tags | gaps | decoded MiB | PNG = xS | A exact | R exact | texels exact | max delta | cycle groups | index escapes | palette escapes | lossless misses |"
        );
        println!("|---|---:|---:|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|");
        for class in AssetClass::ALL {
            let Some(entry) = scale.classes.get(&class) else {
                continue;
            };

            // A class that is entirely an allowlisted gap has no decoded texels:
            // its transport gates are not applicable, not "exact".
            let gated = entry.texels > 0;
            let coverage = if !gated {
                "n/a".to_string()
            } else if entry.coverage_mismatch == 0 {
                "yes".to_string()
            } else {
                format!("{} texels", entry.coverage_mismatch)
            };

            println!(
                "| {} | {} | {} | {:.1} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                class.name(),
                entry.tags,
                entry.gaps,
                entry.decoded_mib(),
                if entry.identity_mismatch == 0 {
                    "yes"
                } else {
                    "NO"
                },
                coverage,
                if !gated {
                    "n/a".to_string()
                } else if entry.payload_mismatch == 0 {
                    "yes".to_string()
                } else {
                    "no".to_string()
                },
                if gated {
                    format!("{:.3}%", entry.exact_fraction() * 100.0)
                } else {
                    "-".to_string()
                },
                if gated {
                    entry.max_delta.to_string()
                } else {
                    "-".to_string()
                },
                entry.cycle_escapes,
                entry.index_escapes,
                entry.palette_escapes,
                entry.lossless_mismatch
            );
        }
        println!();
        for (pattern, tags) in &scale.gaps {
            println!(
                "allowlisted gap `{pattern}`: {tags} tag(s) absent from the manifest, \
                 the runtime keeps the per-asset fallback"
            );
        }
        println!();

        if let Some(seams) = &scale.seams {
            println!(
                "seam drift: **{}** of {} adjacent tile pairs deviate ({} rows, max delta {}; \
                 {} relation breaks); source palette escapes {}, non-opaque texels {}",
                seams.drift_pairs,
                seams.pairs,
                seams.drift_rows,
                seams.max_delta,
                seams.relation_pairs,
                seams.palette_escapes,
                seams.alpha_escapes
            );

            if !seams.examples.is_empty() {
                println!(
                    "first deviating pairs: {}",
                    seams
                        .examples
                        .iter()
                        .map(|pair| pair.label())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }

            println!();
        }

        println!(
            "HdStats (worst-case match, map `{}`): substituted **{}** tags, \
             {:.1} MiB resident (tiles {:.1} + sprites/shadows {:.1} + chrome {:.1} + \
             UI-cache {:.1} + fonts {:.1}), quota {} ({:.0} MiB)",
            scale.heaviest_world.as_deref().unwrap_or("-"),
            scale.stats.substituted(),
            scale.stats.total_mib(),
            scale.stats.tiles_bytes as f64 / (1024.0 * 1024.0),
            scale.stats.sprites_bytes as f64 / (1024.0 * 1024.0),
            scale.stats.chrome_bytes as f64 / (1024.0 * 1024.0),
            scale.stats.ui_bytes as f64 / (1024.0 * 1024.0),
            scale.stats.fonts_bytes as f64 / (1024.0 * 1024.0),
            if scale.stats.fits_quota(scale.render_scale()) {
                "ok"
            } else {
                "EXCEEDED"
            },
            max_app::hd::vram_quota(scale.render_scale()) as f64 / (1024.0 * 1024.0)
        );
        println!();
    }

    // The gate verdicts, derived from the per-class counters.
    println!("### Gates");
    println!();

    let has_identity_violation = summary.scales.iter().any(|scale| {
        scale.classes.values().any(|entry| {
            entry.identity_mismatch > 0 || entry.missing > 0 || entry.size_mismatch > 0
        })
    });
    let has_coverage_drift = summary.scales.iter().any(|scale| {
        scale.classes.iter().any(|(class, entry)| {
            (class.is_index_domain() || *class == AssetClass::TerrainTile)
                && entry.coverage_mismatch > 0
        })
    });
    let has_index_escape = summary
        .scales
        .iter()
        .any(|scale| scale.classes.values().any(|entry| entry.index_escapes > 0));
    let has_cycle_drift = summary
        .scales
        .iter()
        .any(|scale| scale.classes.values().any(|entry| entry.cycle_escapes > 0));
    let has_palette_drift = summary.palette_mismatches > 0;
    let has_tile_escape = summary.scales.iter().any(|scale| {
        scale
            .classes
            .get(&AssetClass::TerrainTile)
            .is_some_and(|entry| entry.palette_escapes > 0 || entry.alpha_escapes > 0)
    });
    let has_seam_drift = !summary
        .scales
        .iter()
        .all(|scale| scale.seams.as_ref().is_some_and(|report| report.passed()));
    let has_lossless_drift = summary.scales.iter().any(|scale| {
        scale
            .classes
            .values()
            .any(|entry| entry.lossless_mismatch > 0)
    });
    let vram_ok = summary
        .scales
        .iter()
        .all(|scale| scale.stats.fits_quota(scale.render_scale()));
    let freeze_ok = !summary
        .failures
        .iter()
        .any(|failure| failure.contains("freeze") || failure.contains("frozen"));
    let reproduce_ok = summary
        .reproduce
        .as_ref()
        .is_some_and(extract::ReproduceSummary::passed);

    println!(
        "| gate | result | meaning |\n|---|---|---|\n\
         | G0 source identity | {} | every PNG is the re-derived xS source (xBRZ for tiles, the recipe's interface pipeline — xBRZ for the small pictures, the accepted AI x4 for the large ones — xBRZ + index quantization for sprites per recipe, nearest for the rest) |\n\
         | G1 silhouette / coverage | {} | the alpha channel of every index-domain asset is the exact nearest of the original; tiles are opaque |\n\
         | G2 palette indices ⊆ source | {} | no decoded sprite texel uses an index the original frame lacks |\n\
         | G2''' palette and cycle groups | {} | the quantizer measures FRAMEPIC's system palette (no COLOR.PAL placeholder), and every light/smoke cycle group of a source frame stays represented in the bank |\n\
         | G2 tile palette | {} | every tile source texel is a .WRL map-palette colour and opaque |\n\
         | G2' lossless transport | {} | the RGBA8 + zstd sprites return the PNG bit for bit |\n\
         | G3 tile seams | {} | adjacent tile pairs meet with the source colours in the outer 1–2 px band |\n\
         | G5 VRAM quota | {} | the decoded layers of a match fit 105/420 MiB |\n\
         | freeze list | {} | every bank file is in meta/sources.sha256 and unmodified |\n\
         | reproduce x4 | {} | a fresh xBRZ/nearest extract matches meta/sources.sha256 byte for byte |",
        verdict(!has_identity_violation),
        verdict(!has_coverage_drift),
        verdict(!has_index_escape),
        verdict(!has_cycle_drift && !has_palette_drift),
        verdict(!has_tile_escape),
        verdict(!has_lossless_drift),
        verdict(!has_seam_drift),
        verdict(vram_ok),
        verdict(freeze_ok),
        verdict(reproduce_ok)
    );
    println!();

    if let Some(reproduce) = &summary.reproduce {
        println!(
            "reproduce x{}: {}/{} files match the freeze list (`{}`)",
            reproduce.scale,
            reproduce.matched,
            reproduce.files,
            reproduce.directory.display()
        );
        println!();
    }

    let failures = summary.all_failures();

    if failures.is_empty() {
        println!("result: **PASS** — 10 gates green");
    } else {
        println!("result: **FAIL** — {} problem(s)", failures.len());
        println!();

        for failure in failures.iter().take(40) {
            println!("- {failure}");
        }

        if failures.len() > 40 {
            println!("- … and {} more", failures.len() - 40);
        }
    }
}

fn verdict(passed: bool) -> &'static str {
    if passed {
        "pass"
    } else {
        "FAIL"
    }
}

fn option(arguments: &[String], name: &str) -> Option<String> {
    arguments
        .iter()
        .position(|argument| argument == name)
        .and_then(|index| arguments.get(index + 1))
        .cloned()
}

/// Every value of a repeatable option (`--only A --only B`).
fn patterns(arguments: &[String], name: &str) -> Result<Vec<String>> {
    let mut values = Vec::new();
    let mut index = 0;

    while index < arguments.len() {
        if arguments[index] == name {
            let value = arguments
                .get(index + 1)
                .with_context(|| format!("`{name}` needs a pattern"))?;

            values.push(value.clone());
            index += 2;
        } else {
            index += 1;
        }
    }

    Ok(values)
}

/// `--scales 2,4` (the default is every banked scale).
fn scales(arguments: &[String]) -> Result<Vec<u32>> {
    let Some(value) = option(arguments, "--scales") else {
        return Ok(SCALES.to_vec());
    };

    let mut scales = Vec::new();

    for part in value.split(',') {
        let scale: u32 = part
            .trim()
            .parse()
            .with_context(|| format!("`--scales`: `{part}` is not a scale"))?;

        anyhow::ensure!(
            SCALES.contains(&scale),
            "`--scales`: x{scale} is not banked (expected 2 or 4)"
        );

        if !scales.contains(&scale) {
            scales.push(scale);
        }
    }

    anyhow::ensure!(!scales.is_empty(), "`--scales` is empty");

    Ok(scales)
}
