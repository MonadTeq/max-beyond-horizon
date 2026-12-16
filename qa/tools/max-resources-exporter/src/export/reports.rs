//! `manifest.csv`, the class `README.md` and the stdout summary.
//!
//! Split from `export` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// manifest.csv and README.md
// ---------------------------------------------------------------------------

/// Escapes a CSV field (quotes only if it contains a separator).
fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

/// `manifest.csv` — one row per unit type.
pub(super) fn write_manifest(path: &Path, report: &ExportReport) -> Result<()> {
    let mut out = String::from(
        "token,unit_type,name,dir,building,sprite,shadow,portrait,flics,body_frames,turret_frames,firing_frames,connector_frames,shadow_frames,portrait_present,portrait_source,portrait_width,portrait_height,flc_present,flc_frames,flc_file,sprite_width,sprite_height,pngs,bytes,notes\n",
    );

    for unit in &report.units {
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
            csv_field(&unit.token),
            unit.unit_type,
            csv_field(&unit.name),
            csv_field(&format!("{}/{}", unit.class.dir(), unit.token)),
            u8::from(unit.building),
            csv_field(unit.sprite_tag.as_deref().unwrap_or("")),
            csv_field(unit.shadow_tag.as_deref().unwrap_or("")),
            csv_field(unit.portrait_tag.as_deref().unwrap_or("")),
            csv_field(unit.flc_tag.as_deref().unwrap_or("")),
            unit.body_frames,
            unit.turret_frames,
            unit.firing_frames,
            unit.connector_frames,
            unit.shadow_frames,
            u8::from(unit.portrait_source != PortraitSource::None),
            unit.portrait_source.as_str(),
            unit.portrait_width,
            unit.portrait_height,
            u8::from(unit.flc_frames > 0),
            unit.flc_frames,
            csv_field(unit.flc_file.as_deref().unwrap_or("")),
            unit.sprite_width,
            unit.sprite_height,
            unit.pngs,
            unit.bytes,
            csv_field(&unit.notes.join("; ")),
        ));
    }

    fs::write(path, out).with_context(|| format!("запись {}", path.display()))?;

    Ok(())
}

/// The class `README.md` — what was exported, how to regenerate it, statistics.
pub(super) fn write_readme(path: &Path, report: &ExportReport, class: Class) -> Result<()> {
    let (body, turret, firing, connectors, shadow) = report.frame_totals();
    let preview_gifs = report.units.iter().filter(|unit| unit.flc_frames > 1).count();
    let preview_pngs = report.units.iter().filter(|unit| unit.flc_frames == 1).count();
    let without_portrait = report.tokens_without_portrait();
    let without_portrait_png = report.tokens_without_portrait_png();
    let without_animation = report.tokens_without_animation();
    let buildings = report.units.iter().filter(|unit| unit.building).count();
    let mobile = report.units.len() - buildings;
    let payload = report.pngs;
    let dir = class.dir();
    let sample = report
        .units
        .first()
        .map(|unit| unit.token.as_str())
        .unwrap_or("TANK");

    let (title, intro) = match class {
        Class::Units => (
            "the per-unit M.A.X. reference export",
            "The \"one directory per unit type\" export: the hull sprites, the turret, the shot,\n\
the connectors, the shadow, the `P_*` portrait and the FLC animation — everything the\n\
game takes for a specific type through `SC_UNITS` (`sprite` / `shadow` / `portrait` /\n\
`data` / `flics_animation`).\n\n\
The effect types (explosions, smoke, rockets/projectiles, debris) live in\n\
`game-assets/effects/` with the same layout: one exporter, one `SC_UNITS` check.\n\n",
        ),
        Class::Effects => (
            "the M.A.X. effect reference export",
            "The effect `UnitType`s: the explosions (`LNDEXPLD`, `HITEXPLD`, `BLDEXPLD`,\n\
`AIREXPLD`, `SEAEXPLD`), the smoke (`RKTSMOKE`), the rockets and projectiles (`ROCKET`,\n\
`TORPEDO`, `ALNMISSL`, `ALNTBALL`, `ALNABALL`) and the debris (`LRGRUBLE`,\n\
`SMLRUBLE`, `LRGCONES`, …). They are ordinary `UnitType`s in the original data —\n\
the simulation spawns them — but they carry no `SC_UNITS` portrait and no FLC, so a\n\
directory holds the sprite frames, the shadow and a fallback portrait frame.\n\n\
The units live in `game-assets/units/` with the same layout: one exporter, one\n\
`SC_UNITS` check.\n\n",
        ),
    };

    let mut out = String::new();

    out.push_str(&format!("# game-assets/{dir} — {title}\n\n{intro}"));
    out.push_str("```text\n");
    out.push_str(&format!("game-assets/{dir}/\n"));
    out.push_str("├── README.md            this file (in git)\n");
    out.push_str(
        "├── manifest.csv         a row per type: tags, frames, the portrait, FLC (in git)\n",
    );
    out.push_str(&format!("├── {sample}/\n"));
    out.push_str(
        "│   ├── sprites/       frame_XXX.png (the frames), sheet.png (the strip), sprite.json\n",
    );
    match class {
        Class::Units => {
            out.push_str("│   ├── turret/        the turret frames (if any)\n");
            out.push_str("│   ├── firing/        the shot frames (if any)\n");
            out.push_str("│   ├── connectors/    the connector frames (if any)\n");
            out.push_str("│   ├── shadow/        the S_* shadow frames\n");
            out.push_str("│   ├── portrait.png   P_* 300×240 (the window palette) or a fallback\n");
            out.push_str(
                "│   ├── preview.png    the HUD corner portrait: single-frame FLC, window palette, 128×128\n",
            );
            out.push_str(
                "│   ├── preview.gif    the HUD corner animation: multi-frame FLC, 15 FPS, looping\n",
            );
            out.push_str(
                "│   ├── animation/     frame_000.png…, animation.gif, a copy of the .FLC\n",
            );
            out.push_str("│   └── unit.json      the type/name/flags/sources/sizes/animation\n");
        }
        Class::Effects => {
            out.push_str("│   ├── shadow/        the S_* shadow frames (where the type has one)\n");
            out.push_str(
                "│   ├── portrait.png   the fallback frame (the first sprite frame, ×S on black)\n",
            );
            out.push_str("│   └── unit.json      the type/name/flags/sources/sizes\n");
        }
    }
    out.push_str("└── …\n");
    out.push_str("```\n\n");
    out.push_str(&format!(
        "The `<TAG>/` directories are the export itself: they are not committed to git\n\
(`.gitignore` → `game-assets/{dir}/*/`), because they are regenerated from the game\n\
data. `README.md` and `manifest.csv` are committed.\n\n"
    ));

    out.push_str("## How to regenerate\n\n");
    out.push_str("From the repository root:\n\n");
    out.push_str("```sh\n");
    out.push_str("cd qa/tools/max-resources-exporter\n");
    out.push_str("cargo run --release\n");
    out.push_str("```\n\n");
    out.push_str(
        "The default paths are relative to the tool directory (three levels below the\n\
repository root): `../../../origins/max-original/MAX.RES`,\n\
`../../../origins/max-original/COLOR.PAL`, `../../../origins/max-original/*.FLC`,\n\
`../../../game-client/crates/max_app/data/cargo_unit_data.json`,\n\
`../../../origins/max-cpp-port/assets/PATCHES.RES` for the `SC_UNITS` cross-check,\n\
the output — `../../../game-assets` (both class roots). Any path is overridden by a\n\
flag:\n\n",
    );
    out.push_str("```sh\n");
    out.push_str("cargo run --release -- \\\n");
    out.push_str("  --res ../../../origins/max-original/MAX.RES \\\n");
    out.push_str("  --pal ../../../origins/max-original/COLOR.PAL \\\n");
    out.push_str("  --flc-dir ../../../origins/max-original \\\n");
    out.push_str("  --units ../../../game-client/crates/max_app/data/cargo_unit_data.json \\\n");
    out.push_str("  --patches ../../../origins/max-cpp-port/assets/PATCHES.RES \\\n");
    out.push_str("  --out ../../../game-assets \\\n");
    out.push_str("  --only TANK,MININGST\n");
    out.push_str("```\n\n");
    out.push_str(
        "Without `--patches` the `SC_UNITS` cross-check is skipped (the mapping is still\n\
read from `cargo_unit_data.json`). A repeated run is **idempotent**: the files are\n\
rewritten with the same bytes, and everything extra in the type directories (and\n\
the directories of types absent among the 93) is deleted — no garbage remains.\n\n",
    );

    out.push_str("## The last export statistics\n\n");
    out.push_str("| Metric | Value |\n|---|---:|\n");
    out.push_str(&format!(
        "| The types in `{dir}/` | **{}** |\n",
        report.units.len()
    ));
    out.push_str(&format!(
        "| — buildings / mobile | {buildings} / {mobile} |\n"
    ));
    out.push_str(&format!(
        "| Directories in `{dir}/` | {} |\n",
        report.units.len()
    ));
    out.push_str(&format!("| The PNGs total | **{payload}** |\n"));
    out.push_str(&format!(
        "| The directory volume | {:.1} MB |\n",
        report.bytes as f64 / (1024.0 * 1024.0)
    ));
    out.push_str(&format!("| The hull frames | {body} |\n"));
    out.push_str(&format!("| The turret frames | {turret} |\n"));
    out.push_str(&format!("| The shot frames | {firing} |\n"));
    out.push_str(&format!("| The connector frames | {connectors} |\n"));
    out.push_str(&format!("| The shadow frames | {shadow} |\n"));
    out.push_str(&format!(
        "| The `P_*` portraits (300×240) | **{}** |\n",
        report.portraits()
    ));
    out.push_str(&format!(
        "| The fallback portraits (a sprite frame) | {} |\n",
        report.portrait_fallbacks()
    ));
    out.push_str(&format!(
        "| The types without `portrait.png` at all | {} |\n",
        report.tokens_without_portrait_png().len()
    ));
    out.push_str(&format!(
        "| The types with an FLC animation | **{}** ({} different `.FLC`) |\n",
        report.animations(),
        report.flc_files()
    ));
    out.push_str(&format!(
        "| The types with a HUD preview | **{}** ({} animated `.gif`, {} static `.png`) |\n",
        report.animations(),
        preview_gifs,
        preview_pngs
    ));
    out.push_str(&format!(
        "| The types without an animation | {} |\n",
        without_animation.len()
    ));
    out.push_str(&format!(
        "| The `SC_UNITS` cross-check | {} |\n\n",
        match &report.sc_units {
            Some(check) if check.is_ok() => {
                format!("✔ {} entries, {} fields", check.units, check.fields)
            }
            Some(check) => format!("✘ {} mismatches", check.mismatches.len()),
            None => "not performed (`--patches` not found)".to_string(),
        }
    ));

    out.push_str("### Who has no `P_*` portrait\n\n");
    out.push_str(
        "The service and \"common\" types (debris, covers, explosions, rockets, `WALDO`): in\n\
`SC_UNITS` they have `portrait = INVALID_ID`. For them `portrait.png` is a fallback from\n\
the first sprite frame, scaled by an integer factor on a black background\n\
(`unit.json` → `portrait.source = \"fallback\"`, `portrait.scale`).\n\n",
    );
    if without_portrait.is_empty() {
        out.push_str("None in this class.\n\n");
    } else {
        out.push_str(&format!(
            "{} type(s): `{}`\n\n",
            without_portrait.len(),
            without_portrait.join("`, `")
        ));
    }

    if !without_portrait_png.is_empty() {
        out.push_str(&format!(
            "Entirely without `portrait.png` (neither `P_*` nor a sprite for the fallback —\n\
a type cut out of the game): `{}` — only `unit.json` in its directory.\n\n",
            without_portrait_png.join("`, `")
        ));
    }

    out.push_str("### Who has no FLC animation\n\n");
    out.push_str(
        "Most of them have `flics_animation = INVALID_ID` (the effects, rockets, debris,\n\
`HARVSTER`, `WALDO`); `MASTER` has the `F_MASTER` tag, but the resource itself (and the\n\
file) is absent from the game data. Such types have no `animation/` directory\n\
(in `unit.json` → `animation: null`).\n\n",
    );
    if without_animation.is_empty() {
        out.push_str("None in this class.\n\n");
    } else {
        out.push_str(&format!(
            "{} type(s): `{}`\n\n",
            without_animation.len(),
            without_animation.join("`, `")
        ));
    }

    out.push_str("## How it works\n\n");
    out.push_str(concat!(
        "* **The sprites** — `max_assets::sprite`, the multi-frame RLE from `MAX.RES`.\n",
        "  The hull frames come by `image_base..+image_count` from `D_*`\n",
        "  (`max_assets::sprite::FrameInfo`), the turret/shot/connectors — by\n",
        "  `turret_image_base`/`firing_image_base`/`connector_image_base` from the same\n",
        "  `D_*`. The pixels — the `COLOR.PAL` indices (6-bit → ×4), the skipped RLE\n",
        "  pixels are transparent.\n",
        "* **The strip** `sprites/sheet.png` — the horizontal hull-frame layout by the hot\n",
        "  point, as in `game-assets/README.md` §\"The frame strip\" (for\n",
        "  `INFANTRY`/`COMMANDO` it is up to ~25 000 px wide: 200 frames, the cell extends\n",
        "  by the hot point).\n",
        "* **The shadow** `S_*` — a mask: black, the alpha 160.\n",
        "* **The portrait** `P_*` — a 300×240 big image; the indices are converted by the\n",
        "  **window palette** (`FRAMEPIC`), like the port's `CargoMenu`/`BuildMenu`\n",
        "  (`WindowManager_LoadBigImage(..., palette_from_image = false)`). The `P_*` own\n",
        "  palette differs from the window palette by units in the low bits — the picture is\n",
        "  the same.\n",
        "* **The FLC** — `F_*` from `MAX.RES` is a file reference (`tank03.flc`); the frames\n",
        "  are decoded by `max_assets::flic` and written as PNGs by the frame's own\n",
        "  `COLOR_256` palette, `animation.gif` is assembled by its own GIF89a encoder\n",
        "  (`src/gif.rs`: LZW + the per-frame local palettes), the source `.FLC` is copied\n",
        "  next to it.\n",
        "* **The HUD preview** — the same FLC frames with the indices through the **window\n",
        "  palette** (`FRAMEPIC`), 1:1 at the top-left of a black 128×128 canvas; a single\n",
        "  frame becomes `preview.png`, a multi-frame FLC becomes the looping `preview.gif`\n",
        "  at the game's 15 FPS: the `WINDOW_CORNER_FLIC` portrait the game shows when the\n",
        "  unit is selected (frozen on frame 0 until clicked).\n",
        "* **`sprite.json`** — 1:1 with `FrameInfo`: `image_base`, `image_count`,\n",
        "  `turret_image_*`, `firing_image_*`, `connector_image_*`, `angle_offsets`,\n",
        "  plus the sizes/hot points of every exported frame and the strip dimensions.\n\n",
    ));

    out.push_str("## The checks\n\n");
    out.push_str(
        "`cargo test` in `qa/tools/max-resources-exporter` (the numbers — see the\n\
\"The last export statistics\" table above):\n\n",
    );
    out.push_str(concat!(
        "* the counters: 93 directories across both class roots (all `UnitType`), the\n",
        "  number of `P_*` portraits, the fallback portraits and the FLC types are checked\n",
        "  against the real data;\n",
        "* the PNG sizes match the sprite frames, `portrait.png` — 300×240, the HUD previews\n",
        "  (`preview.png` / `preview.gif`) — 128×128;\n",
        "* `sprite.json` matches `D_*` (`image_base`/`image_count`/\n",
        "  `turret_*`/`firing_*`/`connector_*`/`angle_offsets`) and the exported-frame\n",
        "  count of each of the 92 sprite types;\n",
        "* `animation.gif` is a real GIF89a (the block parse + the FLC frame count);\n",
        "* a repeated export gives the same bytes and leaves no garbage.\n",
    ));

    fs::write(path, out).with_context(|| format!("запись {}", path.display()))?;

    Ok(())
}

/// Summary for stdout.
pub fn summary(report: &ExportReport) -> String {
    let (body, turret, firing, connectors, shadow) = report.frame_totals();
    let mut out = String::new();

    out.push_str(&format!(
        "типов: {} (юнитов {}, эффектов {}; зданий {}, мобильных {}), PNG: {}, {:.1} МБ\n",
        report.units.len(),
        report.class_units(Class::Units).len(),
        report.class_units(Class::Effects).len(),
        report.units.iter().filter(|unit| unit.building).count(),
        report.units.iter().filter(|unit| !unit.building).count(),
        report.pngs,
        report.bytes as f64 / (1024.0 * 1024.0)
    ));
    out.push_str(&format!(
        "кадры: корпус {body}, башня {turret}, выстрел {firing}, коннекторы {connectors}, тень {shadow}\n"
    ));
    out.push_str(&format!(
        "портреты: {} P_* + {} fallback; анимации: {} типов / {} файлов FLC, без анимации: {}\n",
        report.portraits(),
        report.portrait_fallbacks(),
        report.animations(),
        report.flc_files(),
        report.tokens_without_animation().len()
    ));

    if let Some(check) = &report.sc_units {
        out.push_str(&format!(
            "SC_UNITS: {} записей, {} полей сверено\n",
            check.units, check.fields
        ));
    }

    for error in &report.errors {
        out.push_str(&format!("  ошибка: {error}\n"));
    }

    out
}
