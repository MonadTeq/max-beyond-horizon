//! Unit tests of the PNG helpers and the channel diff (`art-bank::png`).

use super::*;

fn temp_dir(label: &str) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT: AtomicU32 = AtomicU32::new(0);

    let dir = std::env::temp_dir().join(format!(
        "art-bank-png-{label}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();

    dir
}

#[test]
fn a_written_png_reads_back_byte_for_byte() {
    let dir = temp_dir("roundtrip");
    let path = dir.join("nested/ui_panel_x2.png");
    let pixels: Vec<u8> = (0..4 * 3 * 4).map(|index| (index * 5) as u8).collect();

    write(&path, 4, 3, &pixels).unwrap();
    let (width, height, read) = read(&path).unwrap();

    std::fs::remove_dir_all(&dir).ok();

    assert_eq!((width, height), (4, 3));
    assert_eq!(read, pixels);
}

#[test]
fn an_empty_or_truncated_buffer_is_rejected() {
    let dir = temp_dir("reject");
    let path = dir.join("bad.png");

    assert!(write(&path, 0, 1, &[]).is_err());
    assert!(write(&path, 2, 2, &[0; 15]).is_err());

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_nearest_upscale_repeats_each_texel_into_a_square_block() {
    let pixels = vec![
        1, 2, 3, 4, //
        5, 6, 7, 8,
    ];
    let upscaled = nearest_upscale(2, 1, &pixels, 3);

    assert_eq!(upscaled.len(), 6 * 3 * 4);

    // Every block of the first source texel is the same colour.
    for y in 0..3u32 {
        for x in 0..3u32 {
            let at = ((y * 6 + x) * 4) as usize;
            assert_eq!(&upscaled[at..at + 4], &[1, 2, 3, 4], "({x}, {y})");
        }
    }

    for y in 0..3u32 {
        for x in 3..6u32 {
            let at = ((y * 6 + x) * 4) as usize;
            assert_eq!(&upscaled[at..at + 4], &[5, 6, 7, 8], "({x}, {y})");
        }
    }
}

#[test]
fn an_upscale_by_one_is_the_identity() {
    let pixels: Vec<u8> = (0..16).collect();

    assert_eq!(nearest_upscale(2, 2, &pixels, 1), pixels);
}

#[test]
fn the_diff_separates_the_transport_channels() {
    let source = vec![
        10, 0, 0, 255, //
        20, 0, 0, 255,
    ];
    let payload_shifted = vec![
        11, 0, 0, 255, //
        20, 0, 0, 255,
    ];
    let coverage_lost = vec![
        10, 0, 0, 255, //
        20, 0, 0, 0,
    ];

    let payload = diff(&source, &payload_shifted);
    assert_eq!(payload.r, 1);
    assert_eq!(payload.a, 0);
    assert_eq!(payload.rgba, 1);
    assert_eq!(payload.max_delta, 1);
    assert!(!payload.is_identical());
    assert!(payload.coverage_identical());

    let coverage = diff(&source, &coverage_lost);
    assert_eq!(coverage.a, 1);
    assert_eq!(coverage.max_delta, 255);
    assert!(!coverage.coverage_identical());

    let same = diff(&source, &source);
    assert!(same.is_identical());
    assert_eq!(same.texels, 2);
    assert_eq!(same.max_delta, 0);
}

#[test]
fn the_index_set_counts_only_painted_texels() {
    let index_map = vec![
        7, 0, 0, 255, //
        9, 0, 0, 0, // transparent: 9 must not count
        7, 0, 0, 255,
    ];
    let set = index_set(&index_map);

    assert!(set[7]);
    assert!(
        !set[9],
        "the payload of a transparent texel is not an index"
    );
    assert!(!set[0]);
}
