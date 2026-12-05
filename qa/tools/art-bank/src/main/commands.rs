//! The subcommand handlers: option parsing, the driver call and the report.
//!
//! Split from `main` under HR-2.2; behaviour-neutral.

use super::args::{option, patterns, scales};
use super::print_check::print_check;
use super::print_preview::{
    print_portraits, print_preview, print_preview_tiles, print_preview_ui, print_quantize,
    print_quantize_tiles, print_quantize_ui, print_render,
};
use super::print_sources::{print_extract, print_freeze};
use super::print_stability::print_stability;
use super::*;

pub(super) fn extract_command(arguments: &[String]) -> Result<()> {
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

pub(super) fn preview_command(arguments: &[String]) -> Result<()> {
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
pub(super) fn portraits_command(arguments: &[String]) -> Result<()> {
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
pub(super) fn preview_ui_command(arguments: &[String]) -> Result<()> {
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
pub(super) fn quantize_ui_command(arguments: &[String]) -> Result<()> {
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

pub(super) fn quantize_command(arguments: &[String]) -> Result<()> {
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

pub(super) fn preview_tiles_command(arguments: &[String]) -> Result<()> {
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
pub(super) fn sprites_command(arguments: &[String]) -> Result<()> {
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

pub(super) fn quantize_tiles_command(arguments: &[String]) -> Result<()> {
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

pub(super) fn render_command(arguments: &[String]) -> Result<()> {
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

pub(super) fn seams_command(arguments: &[String]) -> Result<()> {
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

pub(super) fn stability_command(arguments: &[String]) -> Result<()> {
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

pub(super) fn freeze_command(arguments: &[String]) -> Result<()> {
    let root = bank::find_root(arguments)?;
    let scales = scales(arguments)?;
    let bank = ArtBank::new(&root);
    let summary = extract::freeze(&bank, &scales)?;

    print_freeze(&bank, &summary);

    Ok(())
}

pub(super) fn encode_command(arguments: &[String]) -> Result<()> {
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

pub(super) fn check_command(arguments: &[String]) -> Result<()> {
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
