//! The report of `check`: the per-class table, the accounting and the gate
//! verdicts.
//!
//! Split from `main` under HR-2.2; behaviour-neutral.

use super::*;

/// The report of `check`.
pub(super) fn print_check(summary: &CheckSummary, strict: bool) {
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
