//! The R4/R6 transport contract of the identity bank: what must survive `.ktx2`
//! exactly, and what is allowed to drift.
//!
//! The gates of `art-bank check` are derived from these measurements, so they are
//! asserted here on a synthetic subject with the shape of a real asset:
//!
//! | channel | subject | UASTC LDR 4x4 |
//! |---|---|---|
//! | `A` (coverage / ink) | sprite index map, font atlas | **exact** — the silhouette never drags |
//! | `R` (shadow level) | shadow mask, values `0`/`255` | **exact** |
//! | `R` (palette index) | sprite index map, arbitrary `0..=255` | **drifts by a few indices** |
//!
//! The last row is the one non-obvious property and the reason `check` reports the
//! `R` drift of a sprite instead of gating it: UASTC is a fixed-rate 8 bpp codec with
//! quantized endpoints, not a lossless container. Its `A` channel is exact because
//! the source coverage is binary, which is exactly what gate G1 needs; `R` is gated
//! by G2 instead — no decoded index may leave the set of indices the source frame
//! used.
//!
//! A shadow mask and a font atlas are binary in the payload channel, so both are
//! exact in `R` as well; that is why G2 is an equality check for them.

use std::collections::BTreeMap;
use std::path::PathBuf;

use max_assets::remaster::{RemasterCache, RemasterEntry, RemasterManifest};
use remaster_encode::encode::{encode_rgba, Codec};

/// A throwaway remaster root: one `.ktx2` plus a one-entry manifest.
struct Root {
    dir: PathBuf,
}

impl Root {
    fn new(tag: &str, width: u32, height: u32, rgba: &[u8], codec: Codec) -> Self {
        use std::sync::atomic::{AtomicU32, Ordering};

        static NEXT: AtomicU32 = AtomicU32::new(0);

        let dir = std::env::temp_dir().join(format!(
            "art-bank-transport-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).unwrap();

        let bytes = encode_rgba(rgba, width, height, codec).unwrap();
        std::fs::write(dir.join(format!("{tag}.ktx2")), bytes).unwrap();

        let mut assets = BTreeMap::new();
        assets.insert(
            tag.to_string(),
            RemasterEntry {
                path: format!("{tag}.ktx2"),
                scale: 2,
                palette: None,
                recolor: None,
                shadow: None,
                hash: None,
            },
        );
        let manifest = RemasterManifest { version: 1, assets };
        std::fs::write(
            dir.join(max_assets::remaster::MANIFEST_FILE),
            serde_json::to_string(&manifest).unwrap(),
        )
        .unwrap();

        Self { dir }
    }

    fn resolve(&self, tag: &str) -> (u32, u32, Vec<u8>) {
        let cache = RemasterCache::open(&self.dir);
        let texture = cache.resolve(tag).expect("the tag must resolve");

        (texture.width(), texture.height(), texture.pixels().to_vec())
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A sprite-like index map: a silhouette of long runs, `A = 255` when painted.
fn index_map(width: u32, height: u32) -> Vec<u8> {
    let mut rgba = vec![0u8; (width * height * 4) as usize];

    for y in 0..height {
        for x in 0..width {
            let inside = (x >= 4 && x < width - 4 && y >= 2 && y < height - 3)
                && (x + y >= 12)
                && (x / 7 + y / 5) % 9 != 0;

            if inside {
                let at = ((y * width + x) * 4) as usize;

                rgba[at] = ((x / 3 + y / 4) % 64) as u8 + 40;
                rgba[at + 3] = 255;
            }
        }
    }

    rgba
}

#[test]
fn uastc_keeps_the_coverage_channel_exact() {
    let source = index_map(64, 64);
    let root = Root::new("unit_sprite_TEST_000_x2", 64, 64, &source, Codec::Uastc);
    let (width, height, decoded) = root.resolve("unit_sprite_TEST_000_x2");

    assert_eq!((width, height), (64, 64));

    let mut painted = 0;

    for texel in 0..(width * height) as usize {
        assert_eq!(
            decoded[texel * 4 + 3],
            source[texel * 4 + 3],
            "the coverage of texel {texel} must survive (gate Г1)"
        );

        if source[texel * 4 + 3] != 0 {
            painted += 1;
        }
    }

    assert!(painted > 0);
}

#[test]
fn uastc_drifts_the_palette_index_by_a_bounded_amount() {
    // The measured property of UASTC LDR 4x4 (endpoint quantization): the payload
    // channel of a colour-ramp index map is *not* bit-exact. The gate therefore
    // checks containment (G2), not equality — and the drift stays small.
    let source = index_map(64, 64);
    let root = Root::new("unit_sprite_TEST_000_x2", 64, 64, &source, Codec::Uastc);
    let (_, _, decoded) = root.resolve("unit_sprite_TEST_000_x2");
    let mut drifted = 0;
    let mut max_delta = 0u8;

    for (left, right) in source.chunks_exact(4).zip(decoded.chunks_exact(4)) {
        if left[0] != right[0] {
            drifted += 1;
            max_delta = max_delta.max(left[0].abs_diff(right[0]));
        }
    }

    assert!(
        drifted > 0,
        "UASTC is a fixed-rate codec: a full-range index map must show some drift"
    );
    assert!(
        max_delta <= 32,
        "the drift is a quantization step, not a corruption: max {max_delta}"
    );
}

#[test]
fn rgba_zstd_keeps_the_index_map_bit_exact() {
    // Variant b: the ×2 index maps bypass UASTC. The zstd/RGBA transport must
    // return the source bytes exactly — that is the gate the UASTC ×2 payload
    // failed (7.2 % of texels drifted in the Phase 0 measurement).
    let source = index_map(64, 64);
    let root = Root::new("unit_sprite_TEST_000_x2", 64, 64, &source, Codec::Rgba);
    let (width, height, decoded) = root.resolve("unit_sprite_TEST_000_x2");

    assert_eq!((width, height), (64, 64));
    assert_eq!(
        decoded, source,
        "RGBA8 + zstd is lossless, R and A included"
    );
}

#[test]
fn uastc_keeps_a_shadow_mask_exact() {
    let (width, height) = (64u32, 64u32);
    let mut source = vec![0u8; (width * height * 4) as usize];

    for y in 0..height {
        for x in 0..width {
            let at = ((y * width + x) * 4) as usize;
            let darkened = x > 6 && x < width - 8 && y > 4 && y < height - 5;

            source[at] = if darkened { 255 } else { 0 };
            source[at + 3] = 255;
        }
    }

    let root = Root::new(
        "unit_shadow_TEST_000_x2",
        width,
        height,
        &source,
        Codec::Uastc,
    );
    let (decoded_width, decoded_height, decoded) = root.resolve("unit_shadow_TEST_000_x2");

    assert_eq!((decoded_width, decoded_height), (width, height));
    assert_eq!(decoded, source, "a binary mask is exact in R and A");
}

#[test]
fn uastc_keeps_a_font_atlas_exact() {
    // A font-like atlas: 0/255 ink in the alpha channel only.
    let (width, height) = (320u32, 20u32);
    let mut source = vec![0u8; (width * height * 4) as usize];

    for y in 0..height {
        for x in 0..width {
            let at = ((y * width + x) * 4) as usize;
            let ink = (x / 5 + y / 3) % 7 < 3 && y > 1 && y < height - 2;

            source[at + 3] = if ink { 255 } else { 0 };
        }
    }

    let root = Root::new("font_TEST_x2", width, height, &source, Codec::Uastc);
    let (decoded_width, decoded_height, decoded) = root.resolve("font_TEST_x2");

    assert_eq!((decoded_width, decoded_height), (width, height));
    assert_eq!(decoded, source, "the ink coverage is exact in A");
}

#[test]
fn a_fully_transparent_frame_stays_transparent() {
    // An empty animation frame: the recolor path skips it, and the silhouette path
    // only samples R behind A != 0, so a zero frame must round-trip as zeroes.
    let (width, height) = (32u32, 32u32);
    let source = vec![0u8; (width * height * 4) as usize];
    let root = Root::new(
        "unit_sprite_EMPTY_000_x2",
        width,
        height,
        &source,
        Codec::Uastc,
    );
    let (_, _, decoded) = root.resolve("unit_sprite_EMPTY_000_x2");

    assert_eq!(decoded, source);
}
