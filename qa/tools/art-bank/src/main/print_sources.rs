//! The reports of `extract` (the bank sources) and `freeze` (accepting them as
//! they are on disk).
//!
//! Split from `main` under HR-2.2; behaviour-neutral.

use super::*;

/// A bank of more than this many bytes needs a size policy (the plan's threshold).
const SIZE_THRESHOLD_BYTES: u64 = 300 * 1024 * 1024;

/// The report of `extract`.
pub(super) fn print_extract(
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

/// The report of `freeze`.
pub(super) fn print_freeze(bank: &ArtBank, summary: &FreezeSummary) {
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
