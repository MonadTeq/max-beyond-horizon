//! `meta/recipe.json`: the schema of the recorded production recipe and its
//! reader.
//!
//! Split from `extract` under HR-2.2; behaviour-neutral.

use super::*;

/// The `meta/recipe.json` schema.
#[derive(Debug, Clone, Serialize)]
struct Recipe {
    version: u32,
    phase: u32,
    generator: String,
    method: &'static str,
    note: &'static str,
    /// The sprite scaler of this phase (`identity` after the Phase 1 rollback).
    sprite_scaler: &'static str,
    /// How unit body frames are produced (`identity` | `xbrz`).
    sprite_mode: &'static str,
    /// The quantizer used to put an xBRZ/AI picture back into the index domain.
    quantizer: &'static str,
    /// The terrain-tile pipeline of this phase (`xbrz-locked` by default).
    tile_mode: &'static str,
    /// The tile scaler (xBRZ / nearest) and its context.
    tile_scaler: &'static str,
    /// The tile quantizer (nearest over the `.WRL` map palette).
    tile_quantizer: &'static str,
    /// The tile seam contract (outer band locked to the source edge).
    tile_seams: &'static str,
    /// How the interface pictures are produced (see [`crate::hybrid::UiMode`]).
    chrome: &'static str,
    /// The interface pipeline of the bank (`xbrz` | `hybrid`).
    ui_mode: &'static str,
    /// `true` when the large interface pictures are the accepted AI render.
    ui_large_ai: bool,
    /// Source area at or above which a `SimpleImage` is a large picture.
    ui_large_min_area_px2: u32,
    /// The frozen split of the interface class.
    ui_split: RecipeSplit,
    /// The hybrid provenance and the frozen name list (`Some` in hybrid mode).
    ui_hybrid: Option<RecipeHybrid>,
    /// Model used for the upscale (`None`: no trained network in the bank).
    model: Option<&'static str>,
    /// SHA-256 of the model weights (`None` for a deterministic-only bank).
    weights_sha256: Option<String>,
    /// Owner acceptance date (`None` until the owner accepts the phase).
    acceptance: Option<String>,
    scales: Vec<u32>,
    classes: Vec<RecipeClass>,
    encode: RecipeEncode,
}

/// The interface split recorded in the recipe (counts only: the name list lives in
/// [`RecipeHybrid`], so the xBRZ bank does not carry a list of pictures it does not
/// treat specially).
#[derive(Debug, Clone, Serialize)]
struct RecipeSplit {
    pictures: usize,
    large: usize,
    small: usize,
    large_big_images: usize,
    large_simple_images: usize,
}

/// The hybrid provenance: the accepted AI artifact and the frozen picture list.
#[derive(Debug, Clone, Serialize)]
struct RecipeHybrid {
    rule: &'static str,
    large_x4: &'static str,
    large_x2: &'static str,
    small: &'static str,
    ai_source: &'static str,
    model: &'static str,
    model_weights_sha256: &'static str,
    accepted: &'static str,
    large_names: Vec<String>,
}

/// One class of the recipe, per scale.
#[derive(Debug, Clone, Serialize)]
struct RecipeClass {
    class: &'static str,
    scale: u32,
    tags: usize,
    bytes: u64,
}

/// The encode policy the bank is designed for.
#[derive(Debug, Clone, Serialize)]
struct RecipeEncode {
    index_domain_primary: &'static str,
    picture_primary: &'static str,
}

/// Writes `meta/recipe.json`: deterministic (no timestamp), sorted.
pub(super) fn write_recipe(
    bank: &ArtBank,
    summary: &ExtractSummary,
    tile_mode: TileMode,
    sprite_mode: SpriteMode,
) -> Result<()> {
    let mut classes = Vec::new();

    for scale in &summary.scales {
        for class in AssetClass::ALL {
            if let Some(totals) = scale.classes.get(&class) {
                classes.push(RecipeClass {
                    class: class.name(),
                    scale: scale.scale,
                    tags: totals.tags,
                    bytes: totals.bytes,
                });
            }
        }
    }

    let hybrid = summary.ui_mode == UiMode::Hybrid;
    let split = &summary.ui_split;
    let recipe = Recipe {
        version: 5,
        phase: 5,
        generator: format!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION")),
        method: if hybrid {
            "xbrz+quantize+seam-lock (terrain tiles), xbrz+index-quantization (unit \
             sprites), hybrid interface pictures (large: accepted external-AI x4 + nearest \
             2:1 decimation for x2; small: xbrz+own-palette quantization), nearest \
             (shadows, fonts, procedural UI box prototypes)"
        } else {
            "xbrz+quantize+seam-lock (terrain tiles), xbrz+index-quantization (unit \
             sprites), xbrz+own-palette quantization (every MAX.RES interface picture), \
             nearest (shadows, fonts, procedural UI box prototypes)"
        },
        note: if hybrid {
            "Phase 5: owner decision 2026-12-01 — the interface class is hybrid. Large \
             pictures (every BigImage plus every SimpleImage with a source area of at \
             least 6400 px2: 81 of 536) are the accepted `realesrgan-x4plus` x4 render \
             quantized to the picture's own palette with the exact nearest source alpha \
             (the `quantize-ui` artifact in target/ai-ui/quantized/sources_x4); their x2 \
             source is that x4 picture decimated 2:1 by nearest (even texels), which keeps \
             every palette entry and the exact silhouette. The remaining 455 small \
             pictures keep the deterministic xBRZ pipeline. Terrain tiles, unit sprites, \
             shadows, fonts and the procedural ui_* prototypes are unchanged from Phase 4. \
             The accepted AI artifact is an INPUT of the reproduction, exactly like \
             origins/max-original: `extract --ui-mode hybrid` re-assembles the bank from both, and \
             check/reproduce x4 replay the same assembly."
        } else {
            "Phase 4: owner decision — unit body frames are xBRZ 1.8 (preview, then \
             nearest index of the source frame's own set, exact nearest coverage), the \
             default of the accepted bank; `--sprite-mode identity` keeps the exact xS \
             nearest reference available. Every MAX.RES interface picture — FRAMEPIC, \
             PANELTOP/PANELBTM, 497 SimpleImage buttons/fields/lists and 39 BigImage \
             menu/dialog backgrounds — is the identity RGBA picture upscaled by xBRZ, \
             quantized to the picture's own palette (own palette for a BigImage, the \
             FRAMEPIC window palette for a SimpleImage; tie -> lower index) with the \
             exact nearest coverage (transparent index = A 0). Terrain tiles keep the \
             Phase 2 xbrz-locked pipeline; shadows, fonts and the procedural ui_* \
             prototypes remain the exact xS nearest upscale. No model, no AI."
        },
        sprite_scaler: sprite_mode.scaler(),
        sprite_mode: sprite_mode.name(),
        quantizer: "nearest over the source frame's index set measured in the FRAMEPIC \
                    system palette (slots 0..64/160..256, 6-bit DAC), tie-break: lower index",
        tile_mode: tile_mode.name(),
        tile_scaler: tile_mode.scaler(),
        tile_quantizer: "nearest over the .WRL map palette, tie-break: lower palette index",
        tile_seams: "outer 2 output texels of every tile edge locked to the source edge",
        chrome: summary.ui_mode.description(),
        ui_mode: summary.ui_mode.name(),
        ui_large_ai: hybrid,
        ui_large_min_area_px2: hybrid::LARGE_MIN_AREA_PX2,
        ui_split: RecipeSplit {
            pictures: split.pictures,
            large: split.large,
            small: split.small,
            large_big_images: split.large_big_images,
            large_simple_images: split.large_simple_images,
        },
        ui_hybrid: hybrid.then(|| RecipeHybrid {
            rule: "large = every BigImage + every SimpleImage with a source area >= 6400 px2; \
                   small = the rest",
            large_x4: "accepted AI x4 quantized to the picture's own palette, tie-break: \
                       lower index; coverage = exact nearest source alpha, transparent index \
                       = A 0",
            large_x2: "the AI x4 decimated 2:1 by nearest (even texels): same palette entries, \
                       same exact coverage",
            small: "identity -> xBRZ xS -> own-palette quantization; coverage = exact nearest",
            ai_source: hybrid::AI_DIR,
            model: hybrid::AI_MODEL,
            model_weights_sha256: hybrid::AI_WEIGHTS_SHA256,
            accepted: hybrid::AI_ACCEPTED,
            large_names: split.large_names.clone(),
        }),
        model: hybrid.then_some(hybrid::AI_MODEL),
        weights_sha256: hybrid.then(|| hybrid::AI_WEIGHTS_SHA256.to_string()),
        acceptance: None,
        scales: summary.scales.iter().map(|scale| scale.scale).collect(),
        classes,
        encode: RecipeEncode {
            index_domain_primary: "rgba8+zstd (unit sprites x2/x4); uastc (shadows, fonts)",
            picture_primary: "etc1s",
        },
    };

    let mut json = serde_json::to_string_pretty(&recipe).context("cannot serialize the recipe")?;
    json.push('\n');

    std::fs::create_dir_all(bank.meta())
        .with_context(|| format!("cannot create {}", bank.meta().display()))?;
    let path = bank.meta().join(RECIPE_FILE);

    std::fs::write(&path, json).with_context(|| format!("cannot write {}", path.display()))
}

/// The interface block of `meta/recipe.json`, as the replay and the split gate read
/// it back.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UiRecipe {
    /// The pipeline the bank was assembled with (`xbrz` when absent).
    pub mode: UiMode,
    /// The recorded area threshold, if the recipe carries one.
    pub large_min_area_px2: Option<u32>,
    /// The recorded split, if the recipe carries one.
    pub split: Option<Split>,
}

/// Reads the interface block of the last `extract` (`meta/recipe.json`).
pub fn recipe_ui(bank: &ArtBank) -> UiRecipe {
    /// The counts and the name list of the hybrid block.
    #[derive(serde::Deserialize)]
    struct RecipeSplitFile {
        pictures: usize,
        large: usize,
        small: usize,
        large_big_images: usize,
        large_simple_images: usize,
    }

    #[derive(serde::Deserialize)]
    struct RecipeHybridFile {
        #[serde(default)]
        large_names: Vec<String>,
    }

    #[derive(serde::Deserialize)]
    struct RecipeFile {
        #[serde(default)]
        ui_mode: Option<String>,
        #[serde(default)]
        ui_large_min_area_px2: Option<u32>,
        #[serde(default)]
        ui_split: Option<RecipeSplitFile>,
        #[serde(default)]
        ui_hybrid: Option<RecipeHybridFile>,
    }

    let Ok(text) = std::fs::read_to_string(bank.meta().join(RECIPE_FILE)) else {
        return UiRecipe::default();
    };
    let Ok(recipe) = serde_json::from_str::<RecipeFile>(&text) else {
        return UiRecipe::default();
    };

    UiRecipe {
        mode: recipe
            .ui_mode
            .and_then(|name| UiMode::parse(&name).ok())
            .unwrap_or_default(),
        large_min_area_px2: recipe.ui_large_min_area_px2,
        split: recipe.ui_split.map(|split| Split {
            pictures: split.pictures,
            large: split.large,
            small: split.small,
            large_big_images: split.large_big_images,
            large_simple_images: split.large_simple_images,
            large_names: recipe
                .ui_hybrid
                .map(|hybrid| hybrid.large_names)
                .unwrap_or_default(),
        }),
    }
}

/// The interface mode recorded by the last `extract` (`meta/recipe.json`).
///
/// The reproducibility replay (`check` / `tests/reproduce.rs`) must re-derive the
/// bank with the **same** mode; an older recipe without the field is the xBRZ bank.
pub fn recipe_ui_mode(bank: &ArtBank) -> UiMode {
    recipe_ui(bank).mode
}

/// The tile mode recorded by the last `extract` (`meta/recipe.json`).
///
/// The reproducibility replay (`check` / `tests/reproduce.rs`) must re-derive the
/// bank with the **same** mode; an older recipe without the field falls back to
/// the production default.
pub fn recipe_tile_mode(bank: &ArtBank) -> TileMode {
    /// The two recipe fields the replay needs.
    #[derive(serde::Deserialize)]
    struct RecipeMode {
        #[serde(default)]
        tile_mode: Option<String>,
    }

    std::fs::read_to_string(bank.meta().join(RECIPE_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<RecipeMode>(&text).ok())
        .and_then(|recipe| recipe.tile_mode)
        .and_then(|name| TileMode::parse(&name).ok())
        .unwrap_or_default()
}

/// The sprite mode recorded by the last `extract` (`meta/recipe.json`).
///
/// An older recipe without the field is the Phase 1 xBRZ bank; a fresh identity
/// extract rewrites it. The replay must derive the same bytes as the frozen bank.
pub fn recipe_sprite_mode(bank: &ArtBank) -> SpriteMode {
    #[derive(serde::Deserialize)]
    struct RecipeMode {
        #[serde(default)]
        sprite_mode: Option<String>,
    }

    std::fs::read_to_string(bank.meta().join(RECIPE_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<RecipeMode>(&text).ok())
        .and_then(|recipe| recipe.sprite_mode)
        .and_then(|name| SpriteMode::parse(&name).ok())
        .unwrap_or(SpriteMode::Xbrz)
}
