//! Unit tests of the external-AI helpers (`art-bank::quantize`).

use super::*;
use crate::png::collect_pngs;

#[test]
fn sprite_tags_round_trip_through_the_parser() {
    assert_eq!(
        parse_sprite_tag("unit_sprite_TANK_000_x2"),
        Some(("TANK", 0, 2))
    );
    assert_eq!(
        parse_sprite_tag("unit_sprite_COMMTWR_104_x4"),
        Some(("COMMTWR", 104, 4)),
        "the body resource may be followed by the three-digit frame"
    );
    assert_eq!(parse_sprite_tag("unit_shadow_TANK_000_x2"), None);
    assert_eq!(parse_sprite_tag("terrain_tile_GREEN_1_000_x2"), None);
    assert_eq!(
        parse_sprite_tag("unit_sprite_TANK_000_x3"),
        None,
        "the bank only has x2/x4"
    );
    assert_eq!(parse_sprite_tag("unit_sprite__000_x2"), None);
}

#[test]
fn pngs_are_collected_recursively_in_a_stable_order() {
    let root =
        std::env::temp_dir().join(format!("art-bank-quantize-collect-{}", std::process::id()));
    let nested = root.join("ai-out").join("batch");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(root.join("b.png"), b"b").unwrap();
    std::fs::write(nested.join("a.png"), b"a").unwrap();
    std::fs::write(nested.join("notes.txt"), b"x").unwrap();

    let mut paths = Vec::new();
    collect_pngs(&root, &mut paths).unwrap();

    assert_eq!(
        paths,
        vec![root.join("ai-out/batch/a.png"), root.join("b.png")]
    );

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn a_missing_input_directory_is_reported() {
    let mut paths = Vec::new();

    assert!(collect_pngs(Path::new("__no_such_ai_output__"), &mut paths).is_err());
}
