//! The reports of the preview, quantize, render and portrait commands.
//!
//! Split from `main` under HR-2.2; behaviour-neutral.

use super::*;

/// The report of `portraits`.
pub(super) fn print_portraits(summary: &PortraitSummary) {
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
pub(super) fn print_preview_ui(summary: &UiPreviewSummary) {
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
pub(super) fn print_quantize_ui(summary: &UiQuantizeSummary) {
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
pub(super) fn print_preview(summary: &PreviewSummary) {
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
pub(super) fn print_quantize(summary: &QuantizeSummary) {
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
         into `game-assets/hd/sources_x<S>/` and run `art-bank freeze`."
    );
}

/// The report of `preview-tiles`.
pub(super) fn print_preview_tiles(summary: &TilePreviewSummary) {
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
pub(super) fn print_quantize_tiles(summary: &TileQuantizeSummary) {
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
         PNGs into `game-assets/hd/sources_x<S>/`, record the model in \
         `meta/recipe.json` and run `art-bank freeze`."
    );
}

/// The report of `render`.
pub(super) fn print_render(summary: &RenderSummary) {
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
