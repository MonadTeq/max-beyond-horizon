//! CLI of the SDF generator (`docs/graphics/sdf-pipeline-design.md` G1).
//!
//! ```text
//! sdfgen sample    [--root DIR] [--out DIR]
//! sdfgen generate  [--sources DIR] [--out DIR] [--verify]
//! sdfgen freeze    [--root DIR]
//! sdfgen check     [--root DIR]
//! sdfgen reproduce [--root DIR] [--out DIR]
//! ```
//!
//! `sample` needs the licensed `origins/max-original/MAX.RES` (a local/dev
//! step). `generate`, `freeze`, `check` and `reproduce` read only the committed
//! coverage PNGs. The tool prints a markdown report; `check` and `reproduce`
//! exit non-zero on a hard-gate failure, so they can be a CI step.

use anyhow::{bail, Result};

use sdfgen::check::check;
use sdfgen::reproduce::run as reproduce;
use sdfgen::sample::run as sample;
use sdfgen::{directory_option, find_root, freeze, generate, golden, stage, Layout};

fn main() -> Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();

    match arguments.first().map(String::as_str) {
        Some("sample") => sample_command(&arguments),
        Some("generate") => generate_command(&arguments),
        Some("freeze") => freeze_command(&arguments),
        Some("check") => check_command(&arguments),
        Some("reproduce") => reproduce_command(&arguments),
        Some("stage") => stage_command(&arguments),
        Some("golden") => golden_command(&arguments),
        Some("help" | "-h" | "--help") | None => {
            usage();

            Ok(())
        }
        Some(other) => {
            usage();
            bail!("unknown subcommand: {other}")
        }
    }
}

fn usage() {
    println!(
        "sdfgen — build-time signed-distance-field generator for class-A sprites\n\
         \n\
         usage: sdfgen <command> [options]\n\
         \x20      sdfgen sample    [--root DIR] [--out DIR]\n\
         \x20      sdfgen generate  [--sources DIR] [--out DIR] [--verify]\n\
         \x20      sdfgen freeze    [--root DIR]\n\
         \x20      sdfgen check     [--root DIR]\n\
         \x20      sdfgen reproduce [--root DIR] [--out DIR]\n\
         \x20      sdfgen stage     [--root DIR] [--bank DIR] [--remaster DIR]\n\
         \x20      sdfgen golden    [--root DIR] [--update]\n\
         \n\
         commands:\n\
         \x20 sample     decode the 80 class-A body resources from MAX.RES into\n\
         \x20            game-assets/hd/sdf-sources/*.png (255 = covered,\n\
         \x20            0 = transparent) and write meta/sdf-recipe.json; needs\n\
         \x20            origins/max-original/MAX.RES\n\
         \x20 generate   coverage PNG -> two-pass 8SSEDT field -> R8 UNORM KTX2 +\n\
         \x20            Zstandard, game-assets/hd/sdf/*.ktx2 + sdf-manifest.json;\n\
         \x20            --verify re-encodes every field in-process and fails on a\n\
         \x20            byte difference\n\
         \x20 freeze     re-write meta/sdf-sources.sha256 over the PNGs on disk\n\
         \x20            (accepts a hand edit without re-running the generator)\n\
         \x20 check      verify the freeze list, re-derive every field and compare\n\
         \x20            it with sdf-manifest.json; exits non-zero on failure\n\
         \x20 reproduce  re-derive the bank into a scratch directory and compare\n\
         \x20            every file byte-for-byte with the committed bank\n\
         \x20 stage      copy the committed field bank into the runtime remaster\n\
         \x20            root and merge the sdf_sprite_* tags into its single\n\
         \x20            remaster-manifest.json\n\
         \x20 golden     check the committed SDF golden frames (integer-zoom A/B,\n\
         \x20            fractional smooth A/B) against a fresh render; --update\n\
         \x20            rewrites qa/golden/sdf from the committed sources\n\
         \n\
         defaults:\n\
         \x20 --root DIR      repository root (default: searched upwards from the CWD)\n\
         \x20 --out DIR       sample: sources (default game-assets/hd/sdf-sources);\n\
         \x20                 generate: bank (default game-assets/hd/sdf);\n\
         \x20                 reproduce: scratch (default target/sdfgen-reproduce)\n\
         \x20 --sources DIR   generate: coverage PNG directory (default\n\
         \x20                 game-assets/hd/sdf-sources)\n\
         \x20 --bank DIR      stage: field bank (default game-assets/hd/sdf)\n\
         \x20 --remaster DIR  stage: runtime remaster root (default target/remaster)\n\
         \x20 D5              the field is emitted once at x1:\n\
         \x20                 sdf_sprite_<RES>_<FRAME:03>_x1; the field bank is\n\
         \x20                 game-assets/hd/sdf/"
    );
}

fn sample_command(arguments: &[String]) -> Result<()> {
    let root = find_root(arguments)?;
    let layout = Layout::new(root);
    let out = directory_option(arguments, "--out");
    let summary = sample(&layout.root, out.as_deref())?;

    println!("## sdfgen sample\n");
    println!("| metric | value |\n|---|---|");
    println!("| class-A body resources | {} |", summary.resources);
    println!("| coverage PNG frames | {} |", summary.frames);
    println!("| PNG bytes | {} |", summary.bytes);
    println!("| sources | {} |", summary.sources.display());
    println!("| recipe | {} |", summary.recipe.display());
    println!("\nnext: `sdfgen freeze` then `sdfgen generate --verify`");

    Ok(())
}

fn generate_command(arguments: &[String]) -> Result<()> {
    let root = find_root(arguments)?;
    let layout = Layout::new(root);
    let sources = directory_option(arguments, "--sources").unwrap_or_else(|| layout.sources());
    let out = directory_option(arguments, "--out").unwrap_or_else(|| layout.bank());
    let verify = arguments.iter().any(|argument| argument == "--verify");
    let summary = generate::run(&sources, &out, verify)?;

    println!("## sdfgen generate\n");
    println!("| metric | value |\n|---|---|");
    println!("| fields | {} |", summary.files);
    println!("| KTX2 bytes | {} |", summary.bytes);
    println!("| in-process verify | {} |", summary.verified);
    println!("| sources | {} |", summary.sources.display());
    println!("| bank | {} |", summary.bank.display());
    println!("| manifest | {} |", summary.manifest.display());

    Ok(())
}

fn freeze_command(arguments: &[String]) -> Result<()> {
    let root = find_root(arguments)?;
    let layout = Layout::new(root);
    let summary = freeze::freeze(&layout)?;

    println!("## sdfgen freeze\n");
    println!("| metric | value |\n|---|---|");
    println!("| entries | {} |", summary.entries);
    println!("| PNG bytes | {} |", summary.bytes);
    println!("| freeze list | {} |", summary.path.display());

    Ok(())
}

fn check_command(arguments: &[String]) -> Result<()> {
    let root = find_root(arguments)?;
    let layout = Layout::new(root);
    let summary = check(&layout)?;

    print!("{}", summary.report());
    if !summary.ok() {
        std::process::exit(1);
    }

    Ok(())
}

fn reproduce_command(arguments: &[String]) -> Result<()> {
    let root = find_root(arguments)?;
    let layout = Layout::new(root);
    let out = directory_option(arguments, "--out");
    let summary = reproduce(&layout, out.as_deref())?;

    print!("{}", summary.report());
    if !summary.ok {
        std::process::exit(1);
    }

    Ok(())
}

fn stage_command(arguments: &[String]) -> Result<()> {
    let root = find_root(arguments)?;
    let layout = Layout::new(root);
    let bank = directory_option(arguments, "--bank").unwrap_or_else(|| layout.bank());
    let remaster = directory_option(arguments, "--remaster").unwrap_or_else(|| layout.remaster());
    let summary = stage::run(&bank, &remaster)?;

    println!("## sdfgen stage\n");
    println!("| metric | value |\n|---|---|");
    println!("| fields | {} |", summary.fields);
    println!("| staged bytes | {} |", summary.bytes);
    println!("| remaster root | {} |", summary.remaster.display());
    println!("| manifest | {} |", summary.manifest.display());

    Ok(())
}

fn golden_command(arguments: &[String]) -> Result<()> {
    let root = find_root(arguments)?;
    let layout = Layout::new(root);

    if arguments.iter().any(|argument| argument == "--update") {
        let rendered = golden::write_all(&layout)?;
        println!("## sdfgen golden --update\n");
        println!("| metric | value |\n|---|---|");
        println!("| frames written | {} |", rendered.frames.len());
        println!(
            "| integer A/B pairs identical | {}/{} |",
            rendered.hard_equal, rendered.hard_pairs
        );
        println!(
            "| smooth partial-coverage pixels | {} |",
            rendered.smooth_partial_pixels
        );
        println!("| golden | {} |", layout.golden().display());

        return Ok(());
    }

    let summary = golden::check(&layout)?;
    print!("{}", summary.report());
    if !summary.ok() {
        std::process::exit(1);
    }

    Ok(())
}
