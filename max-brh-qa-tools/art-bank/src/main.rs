//! CLI of the art-bank tool.
//!
//! Three subcommands (`hd-art-production.md`, Phase 0):
//!
//! * `extract` — writes the identity bank (`max-brh-assets/hd/sources_x2`,
//!   `sources_x4`, `meta/`);
//! * `encode` — stages the bank and runs `remaster-encode` over it, producing
//!   `target/remaster/*.ktx2` + `remaster-manifest.json` (mixed primary codec: UASTC
//!   for the index-domain classes, ETC1S for the pictures);
//! * `check` — re-derives the identity assets, verifies the freeze list, the PNGs
//!   and the decoded `.ktx2` (gates Г1/Г2), and prints the `HdPresenter::stats`
//!   accounting including the VRAM quota gate.
//!
//! The tool prints a markdown report on stdout (the project's reports are markdown)
//! and a one-line verdict per gate; `check` exits non-zero when a hard gate fails,
//! so it can be used as a build step.

use std::path::PathBuf;

use anyhow::{Context, Result};

use art_bank::bank::{ArtBank, AssetClass, SCALES};
use art_bank::check::CheckSummary;
use art_bank::encode::POLICY;
use art_bank::extract::ExtractSummary;
use art_bank::{bank, check, encode, extract};

/// A bank of more than this many bytes needs a size policy (the plan's threshold).
const SIZE_THRESHOLD_BYTES: u64 = 300 * 1024 * 1024;

fn main() -> Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();

    match arguments.first().map(String::as_str) {
        Some("extract") => extract_command(&arguments),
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
        "art-bank — Phase 0 identity art bank for the HD remaster\n\
         \n\
         usage: art-bank <command> [--root DIR] [--scales 2,4]\n\
         \x20      art-bank encode [--out DIR] [--verify]\n\
         \x20      art-bank check [--strict]\n\
         \n\
         commands:\n\
         \x20 extract  write max-brh-assets/hd/sources_x<S>/*.png (exact nearest xS\n\
         \x20          upscale of the original data) plus meta/recipe.json and the\n\
         \x20          freeze list meta/sources.sha256\n\
         \x20 encode   stage the bank and encode it with remaster-encode:\n\
         \x20          target/remaster/*.ktx2 + remaster-manifest.json\n\
         \x20          ({POLICY})\n\
         \x20          the x2 index sprites are an allowlisted gap and are not encoded\n\
         \x20 check    re-derive the identity assets, verify the freeze list, the PNGs\n\
         \x20          and the decoded .ktx2 (gates G1/G2), validate the allowlisted gaps,\n\
         \x20          replay extract --scales 4 against the freeze list, and print the\n\
         \x20          HdStats accounting and the VRAM quota gate\n\
         \n\
         options:\n\
         \x20 --root DIR      repository root with max-original/MAX.RES\n\
         \x20                 (default: searched upwards from the CWD)\n\
         \x20 --scales LIST   presentation scales, comma separated (default 2,4)\n\
         \x20 --out DIR       encode: .ktx2 + manifest directory (default target/remaster)\n\
         \x20 --verify        encode: re-encode every file in-process and compare\n\
         \x20 --strict        check: also fail on picture-class (ETC1S) differences"
    );
}

fn extract_command(arguments: &[String]) -> Result<()> {
    let root = bank::find_root(arguments)?;
    let scales = scales(arguments)?;
    let bank = ArtBank::new(&root);
    let summary = extract::run(&bank, &scales)?;

    print_extract(&bank, &summary);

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
        "encoder: remaster-encode (ktx-rs {}) · both codecs per tag · ETC1S quality {}, \
         UASTC flags {} · {} thread",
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
fn print_extract(bank: &ArtBank, summary: &ExtractSummary) {
    println!("## art-bank extract — identity sources (exact nearest xS)");
    println!();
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

/// The report of `check`.
fn print_check(summary: &CheckSummary, strict: bool) {
    println!("## art-bank check — identity gates");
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
            "| class | tags | gaps | decoded MiB | PNG = xS | A exact | R exact | texels exact | max delta | index escapes |"
        );
        println!("|---|---:|---:|---:|---|---:|---:|---:|---:|---:|");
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
                "| {} | {} | {} | {:.1} | {} | {} | {} | {} | {} | {} |",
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
                entry.index_escapes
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
        println!(
            "HdStats (worst-case match, map `{}`): substituted **{}** tags, \
             {:.1} MiB resident (tiles {:.1} + sprites/shadows {:.1} + chrome {:.1} + fonts {:.1}), \
             quota {} ({:.0} MiB)",
            scale.heaviest_world.as_deref().unwrap_or("-"),
            scale.stats.substituted(),
            scale.stats.total_mib(),
            scale.stats.tiles_bytes as f64 / (1024.0 * 1024.0),
            scale.stats.sprites_bytes as f64 / (1024.0 * 1024.0),
            scale.stats.chrome_bytes as f64 / (1024.0 * 1024.0),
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
        scale
            .classes
            .iter()
            .any(|(class, entry)| class.is_index_domain() && entry.coverage_mismatch > 0)
    });
    let has_index_escape = summary
        .scales
        .iter()
        .any(|scale| scale.classes.values().any(|entry| entry.index_escapes > 0));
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
         | Г0 bank identity | {} | every PNG is the exact xS nearest upscale of the source |\n\
         | Г1 silhouette / coverage | {} | the alpha channel of every index-domain asset is exact |\n\
         | Г2 palette indices ⊆ source | {} | no decoded sprite texel uses an index the source frame lacks |\n\
         | Г5 VRAM quota | {} | the decoded layers of a match fit 105/420 MiB |\n\
         | freeze list | {} | every bank file is in meta/sources.sha256 and unmodified |\n\
         | allowlisted gaps | {} | only the owner-approved x2 index sprites are absent, declared with the policy reason |\n\
         | reproduce x4 | {} | a fresh nearest extract matches meta/sources.sha256 byte for byte |",
        verdict(!has_identity_violation),
        verdict(!has_coverage_drift),
        verdict(!has_index_escape),
        verdict(vram_ok),
        verdict(freeze_ok),
        verdict(summary.gaps_ok),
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
        println!("result: **PASS** — {} gates green", 7);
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
