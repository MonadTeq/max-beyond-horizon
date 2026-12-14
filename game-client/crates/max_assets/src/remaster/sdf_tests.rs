//! Unit tests of the SDF field bank: tag grammar, R8 validation, the raw R8
//! KTX2 header path and the per-asset fallback. The real Zstandard R8 fixture
//! lives in `tests/remaster.rs` (public API).

use super::*;
use crate::remaster::{RemasterCache, RemasterEntry, RemasterManifest};

fn entry() -> RemasterEntry {
    RemasterEntry {
        path: "field.ktx2".to_string(),
        scale: 1,
        palette: None,
        recolor: None,
        shadow: None,
        hash: None,
    }
}

/// A minimal raw R8 UNORM KTX2 (no supercompression, no DFD/KVD/SGD).
fn raw_r8_ktx2(width: u32, height: u32, texels: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0u8; KTX2_HEADER_BYTES + 24];
    bytes[..12].copy_from_slice(&KTX2_IDENTIFIER);
    bytes[12..16].copy_from_slice(&VK_FORMAT_R8_UNORM.to_le_bytes());
    bytes[16..20].copy_from_slice(&1_u32.to_le_bytes());
    bytes[20..24].copy_from_slice(&width.to_le_bytes());
    bytes[24..28].copy_from_slice(&height.to_le_bytes());
    bytes[36..40].copy_from_slice(&1_u32.to_le_bytes());
    bytes[40..44].copy_from_slice(&1_u32.to_le_bytes());
    bytes[44..48].copy_from_slice(&KTX_SS_NONE.to_le_bytes());

    let level = KTX2_HEADER_BYTES;
    let offset = (KTX2_HEADER_BYTES + 24) as u64;
    bytes[level..level + 8].copy_from_slice(&offset.to_le_bytes());
    bytes[level + 8..level + 16].copy_from_slice(&(texels.len() as u64).to_le_bytes());
    bytes[level + 16..level + 24].copy_from_slice(&(texels.len() as u64).to_le_bytes());
    bytes.extend_from_slice(texels);

    bytes
}

#[test]
fn the_sdf_tag_is_the_x1_namespace_form() {
    assert_eq!(sdf_sprite_tag("TANK", 0), "sdf_sprite_TANK_000_x1");
    assert_eq!(sdf_sprite_tag("CNCT_4W", 123), "sdf_sprite_CNCT_4W_123_x1");
    assert_ne!(
        sdf_sprite_tag("TANK", 7),
        sdf_sprite_tag("TANK", 8),
        "every frame is a separate field"
    );
    assert_ne!(
        sdf_sprite_tag("TANK", 0),
        sdf_sprite_tag("COMMTWR", 0),
        "different resources are different sprites"
    );
    let tag = sdf_sprite_tag("CNCT_4W", 12);
    assert!(
        tag.chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_'),
        "the tag becomes a manifest key and a file name: {tag}"
    );
}

#[test]
fn the_field_validates_dimensions_and_samples_row_major() {
    let field = SdfField::from_distance(3, 2, vec![0, 64, 128, 192, 255, 17]).unwrap();

    assert_eq!((field.width(), field.height()), (3, 2));
    assert_eq!(field.distance().len(), 6);
    assert_eq!(field.sample(0, 0), Some(0));
    assert_eq!(field.sample(2, 1), Some(17));
    assert_eq!(field.sample(3, 0), None);
    assert_eq!(field.sample(0, 2), None);

    assert!(
        SdfField::from_distance(0, 1, vec![]).is_none(),
        "empty width"
    );
    assert!(
        SdfField::from_distance(1, 0, vec![]).is_none(),
        "empty height"
    );
    assert!(
        SdfField::from_distance(2, 2, vec![1, 2, 3]).is_none(),
        "a short field is rejected"
    );
    assert!(
        SdfField::from_distance(2, 2, vec![0; 5]).is_none(),
        "a long field is rejected"
    );
}

#[test]
fn a_raw_r8_ktx2_decodes_to_the_exact_field() {
    let texels = [10_u8, 20, 30, 40, 50, 60];
    let decoded = decode_r8_ktx2(&raw_r8_ktx2(3, 2, &texels), &entry())
        .expect("valid raw R8 KTX2")
        .expect("R8 container is recognized");

    assert_eq!((decoded.width(), decoded.height()), (3, 2));
    assert_eq!(decoded.distance(), &texels);
}

#[test]
fn a_foreign_container_is_not_an_sdf_field() {
    // The RGBA8 index-map transport (vkFormat 37) is not R8.
    let mut rgba = raw_r8_ktx2(1, 1, &[1, 2, 3, 4]);
    rgba[12..16].copy_from_slice(&37_u32.to_le_bytes());
    assert_eq!(
        decode_r8_ktx2(&rgba, &entry()).expect("foreign container is not an error"),
        None
    );

    // A Basis Universal payload (vkFormat 0) is not R8 either.
    let mut basis = raw_r8_ktx2(1, 1, &[0]);
    basis[12..16].copy_from_slice(&0_u32.to_le_bytes());
    assert_eq!(
        decode_r8_ktx2(&basis, &entry()).expect("basis container is not an error"),
        None
    );

    // Not a KTX2 at all.
    assert_eq!(
        decode_r8_ktx2(b"not a ktx2 container", &entry()).expect("garbage is a fallback"),
        None
    );
}

#[test]
fn a_malformed_r8_container_is_a_transcode_error() {
    let mut truncated = KTX2_IDENTIFIER.to_vec();
    truncated.extend_from_slice(&[0_u8; 8]);
    assert!(matches!(
        decode_r8_ktx2(&truncated, &entry()),
        Err(RemasterError::Transcode(_))
    ));

    // Four texels declared, two bytes stored.
    assert!(matches!(
        decode_r8_ktx2(&raw_r8_ktx2(2, 2, &[1, 2]), &entry()),
        Err(RemasterError::Transcode(_))
    ));

    // No levels.
    let mut no_levels = raw_r8_ktx2(1, 1, &[1]);
    no_levels[40..44].copy_from_slice(&0_u32.to_le_bytes());
    assert!(matches!(
        decode_r8_ktx2(&no_levels, &entry()),
        Err(RemasterError::Transcode(_))
    ));
}

#[test]
fn resolve_field_falls_back_per_asset() {
    let root = std::path::Path::new("__no_such_remaster_root__");
    let manifest =
        RemasterManifest::parse(r#"{"assets":{"sdf_sprite_TANK_000_x1":{"path":"ghost.ktx2"}}}"#)
            .unwrap();
    let cache = RemasterCache::with_manifest(root, manifest);

    assert_eq!(cache.resolve_field("unknown_tag"), None);
    assert_eq!(cache.resolve_field("sdf_sprite_TANK_000_x1"), None);
    assert_eq!(cache.resolve_field(""), None);
}
