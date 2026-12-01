//! Unit tests of the extraction driver (`art-bank::extract`).
//!
//! The full extraction is an integration run (it needs the original game data and
//! writes a few hundred megabytes); here the pieces that can go wrong silently are
//! covered: the stale-file sweep, the freeze list format and the totals.

use super::*;
use crate::bank::Asset;

fn temp_dir(label: &str) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT: AtomicU32 = AtomicU32::new(0);

    let dir = std::env::temp_dir().join(format!(
        "art-bank-extract-{label}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();

    dir
}

#[test]
fn stale_pngs_are_removed_and_everything_else_is_left_alone() {
    let dir = temp_dir("stale");
    std::fs::write(dir.join("ui_button_x2.png"), b"old").unwrap();
    std::fs::write(dir.join("README.md"), b"keep").unwrap();

    remove_stale_pngs(&dir).unwrap();

    assert!(!dir.join("ui_button_x2.png").exists());
    assert!(dir.join("README.md").exists());

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_missing_source_directory_is_not_an_error() {
    assert!(remove_stale_pngs(Path::new("no-such-art-bank-directory")).is_ok());
}

#[test]
fn the_freeze_list_is_a_sorted_sha256sum_file() {
    let dir = temp_dir("freeze");
    let bank = ArtBank::new(&dir);
    let freeze = vec![
        ("sources_x4/ui_button_x4.png".to_string(), "bb".repeat(32)),
        ("sources_x2/ui_button_x2.png".to_string(), "aa".repeat(32)),
    ];

    write_freeze(&bank, &freeze).unwrap();
    let read = read_freeze(&bank).unwrap();

    std::fs::remove_dir_all(&dir).ok();

    assert_eq!(read, freeze);
    assert_eq!(read[0].1.len(), 64);
}

#[test]
fn the_bank_sink_writes_named_pngs_and_records_the_hash() {
    let dir = temp_dir("sink");
    let mut freeze = Vec::new();
    let mut sink = BankSink::new(dir.join("sources_x2"), &mut freeze);
    let pixels = vec![9_u8; 4 * 4 * 4];

    sink.asset(Asset::new("ui_panel_x2".to_string(), 4, 4, pixels).unwrap())
        .unwrap();

    let path = dir.join("sources_x2/ui_panel_x2.png");
    assert!(path.is_file());

    let (width, height, rgba) = png::read(&path).unwrap();
    assert_eq!((width, height), (4, 4));
    assert_eq!(rgba.len(), 4 * 4 * 4);

    assert_eq!(sink.files, 1);
    assert_eq!(sink.bytes, std::fs::metadata(&path).unwrap().len());
    assert_eq!(sink.classes[&AssetClass::UiSlot].tags, 1);
    assert_eq!(freeze.len(), 1);
    assert_eq!(freeze[0].0, "sources_x2/ui_panel_x2.png");
    assert_eq!(freeze[0].1, file_sha256(&path).unwrap());

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn freeze_preserves_the_scales_it_was_not_asked_to_freeze() {
    let dir = temp_dir("freeze-scales");
    let bank = ArtBank::new(&dir);

    for scale in [2, 4] {
        let sources = bank.sources(scale);
        std::fs::create_dir_all(&sources).unwrap();
        png::write(
            &sources.join(format!("ui_panel_x{scale}.png")),
            2,
            2,
            &[7_u8; 16],
        )
        .unwrap();
    }

    let freeze_list = vec![
        ("sources_x2/ui_panel_x2.png".to_string(), "aa".repeat(32)),
        ("sources_x4/ui_panel_x4.png".to_string(), "bb".repeat(32)),
    ];
    write_freeze(&bank, &freeze_list).unwrap();

    // Accept only the ×2 edit: the ×4 entry must survive.
    let summary = freeze(&bank, &[2]).unwrap();
    let read = read_freeze(&bank).unwrap();

    assert_eq!(summary.entries, 2);
    assert!(read
        .iter()
        .any(|(path, hash)| path == "sources_x4/ui_panel_x4.png" && *hash == "bb".repeat(32)));
    assert!(read.iter().any(|(path, hash)| {
        path == "sources_x2/ui_panel_x2.png"
            && *hash == file_sha256(&bank.sources(2).join("ui_panel_x2.png")).unwrap()
    }));

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_class_totals_sum_over_the_scales() {
    let summary = ExtractSummary {
        scales: vec![
            ScaleSummary {
                scale: 2,
                classes: BTreeMap::from([(
                    AssetClass::TerrainTile,
                    ClassTotals {
                        tags: 3,
                        bytes: 100,
                    },
                )]),
                files: 3,
                bytes: 100,
            },
            ScaleSummary {
                scale: 4,
                classes: BTreeMap::from([(
                    AssetClass::TerrainTile,
                    ClassTotals {
                        tags: 3,
                        bytes: 400,
                    },
                )]),
                files: 3,
                bytes: 400,
            },
        ],
        bytes: 500,
        ..ExtractSummary::default()
    };

    let totals = summary.class_totals(AssetClass::TerrainTile);

    assert_eq!(totals.tags, 6);
    assert_eq!(totals.bytes, 500);
    assert_eq!(summary.class_totals(AssetClass::Font).tags, 0);
}
