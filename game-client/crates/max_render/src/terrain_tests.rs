use super::*;

fn atlas_with_one_tile(tiles: Vec<u8>, palette: PaletteRgba) -> TerrainAtlas {
    TerrainAtlas {
        palette,
        tiles,
        tile_ids: vec![0],
        tile_count: 1,
        width: 1,
        height: 1,
    }
}

#[test]
fn palette_scales_six_bit_channels() {
    let mut raw = vec![0u8; PALETTE_COLORS * PALETTE_STRIDE];
    raw[0] = 63;
    raw[1] = 32;

    let palette = palette_from_wrl(&raw);

    assert_eq!(palette[0][0], 255, "63 → 255");
    assert_eq!(palette[0][1], 130, "32 → 32*255/63 ≈ 130");
    assert_eq!(palette[0][3], 255, "альфа всегда 255");
}

#[test]
fn palette_keeps_eight_bit_values() {
    let mut raw = vec![0u8; PALETTE_COLORS * PALETTE_STRIDE];
    raw[0] = 200;
    raw[1] = 120;
    raw[2] = 7;

    let palette = palette_from_wrl(&raw);

    assert_eq!(&palette[0][..3], &[200, 120, 7]);
}

#[test]
fn tile_pixels_use_palette() {
    let mut palette = [[0u8, 0, 0, 255]; PALETTE_COLORS];
    palette[3] = [10, 20, 30, 255];

    let mut tiles = vec![0u8; TILE_PIXELS];
    tiles[0] = 3; // (0,0) of the tile
    tiles[TILE_SIZE + 5] = 3; // (5,1)

    let atlas = atlas_with_one_tile(tiles, palette);

    assert_eq!(atlas.tile_pixel(0, 0, 0), Some(Rgba::rgb(10, 20, 30)));
    assert_eq!(atlas.tile_pixel(0, 5, 1), Some(Rgba::rgb(10, 20, 30)));
    assert_eq!(atlas.tile_pixel(0, 1, 0), Some(Rgba::rgb(0, 0, 0)));
    assert_eq!(atlas.tile_pixel(1, 0, 0), None, "нет такого тайла");
    assert_eq!(atlas.tile_pixel(0, 64, 0), None, "за пределами тайла");
}

#[test]
fn cpp_sampling_matches_gfx_decode_map_tile() {
    // `map_tile_zoom_factor = ((64-1)<<16)/(size-1) + 8`;
    // source = `(i*factor)>>16` (`gfx.cpp:128,196`).
    assert_eq!(cpp_tile_sample_offsets(4), vec![0, 21, 42, 63]);
    assert_eq!(
        cpp_tile_sample_offsets(8),
        vec![0, 9, 18, 27, 36, 45, 54, 63]
    );
    assert_eq!(
        cpp_tile_sample_offsets(64),
        (0..64).collect::<Vec<_>>(),
        "зум 1:1 — тождественная выборка"
    );
    assert_eq!(cpp_tile_sample_offsets(1), vec![0]);
}

#[test]
fn cpp_tile_render_samples_tile_corners() {
    let mut palette = [[0u8, 0, 0, 255]; PALETTE_COLORS];
    palette[1] = [10, 20, 30, 255];
    palette[2] = [40, 50, 60, 255];

    let mut tiles = vec![0u8; TILE_PIXELS];
    tiles[0] = 1; // (0,0)
    tiles[TILE_SIZE * TILE_SIZE - 1] = 2; // (63,63)

    let atlas = atlas_with_one_tile(tiles, palette);
    let mut frame = RgbaBuffer::new(4, 4);

    assert_eq!(
        atlas.render_tile_cpp_into(
            &mut frame,
            (0, 0),
            crate::buffer::PixelRect::new(0, 0, 4, 4)
        ),
        16
    );
    assert_eq!(frame.get(0, 0), Some(Rgba::rgb(10, 20, 30)));
    assert_eq!(frame.get(3, 3), Some(Rgba::rgb(40, 50, 60)));
}

#[test]
fn cpp_sampling_for_hd_sources_matches_the_same_formula() {
    // The R3 HD path uses the source dimensions in the very same formula:
    // a 128x128 HD tile sampled at 128 screen pixels is the identity, and a
    // 4x4 landing-screen sample reaches both corners.
    assert_eq!(
        cpp_tile_sample_offsets_for(128, 128),
        (0..128).collect::<Vec<_>>(),
        "a 1:1 HD tile keeps every texel"
    );
    assert_eq!(
        cpp_tile_sample_offsets_for(256, 4),
        vec![0, 85, 170, 255],
        "corners of a 256x256 HD tile"
    );
    let half = cpp_tile_sample_offsets_for(128, 64);
    assert_eq!(half.len(), 64);
    assert_eq!(half[0], 0);
    assert_eq!(half[1], 2);
    assert_eq!(
        half[63], 127,
        "the last screen pixel reaches the last texel"
    );
    // The 64x64 helper is the source=64 case of the generalized one.
    for size in [1, 4, 8, 64] {
        assert_eq!(
            cpp_tile_sample_offsets(size),
            cpp_tile_sample_offsets_for(TILE_SIZE, size),
            "size {size}"
        );
    }
}

#[test]
fn empty_atlas_draws_nothing() {
    let atlas = TerrainAtlas {
        palette: [[0u8, 0, 0, 255]; PALETTE_COLORS],
        tiles: Vec::new(),
        tile_ids: Vec::new(),
        tile_count: 0,
        width: 0,
        height: 0,
    };
    let mut frame = RgbaBuffer::new(8, 8);
    let viewport = Viewport::new(8, 8);

    assert!(atlas.is_empty());
    assert_eq!(atlas.render_into(&mut frame, &viewport), 0);
}

#[test]
fn an_explicit_palette_animates_a_cycle_slot() {
    use crate::palette::COLOR_CYCLES;

    let cycle = COLOR_CYCLES[6]; // first water range, 96..=102
    assert_eq!((cycle.start_index, cycle.end_index), (96, 102));

    let mut palette = [[0u8, 0, 0, 255]; PALETTE_COLORS];
    palette[usize::from(cycle.start_index)] = [200, 10, 10, 255];

    let mut tiles = vec![0u8; TILE_PIXELS];
    tiles[0] = cycle.start_index;

    let atlas = atlas_with_one_tile(tiles, palette);
    let mut animated = palette;
    animated[usize::from(cycle.start_index)] = [10, 200, 10, 255];

    let mut base = RgbaBuffer::new(1, 1);
    let mut moved = RgbaBuffer::new(1, 1);

    assert_eq!(
        atlas.render_tile_into_with_palette(
            &mut base,
            (0, 0),
            crate::buffer::PixelRect::new(0, 0, 1, 1),
            &palette,
        ),
        1
    );
    assert_eq!(
        atlas.render_tile_into_with_palette(
            &mut moved,
            (0, 0),
            crate::buffer::PixelRect::new(0, 0, 1, 1),
            &animated,
        ),
        1
    );

    assert_eq!(base.get(0, 0), Some(Rgba::rgb(200, 10, 10)));
    assert_eq!(
        moved.get(0, 0),
        Some(Rgba::rgb(10, 200, 10)),
        "the terrain follows the animated palette snapshot"
    );
}

#[test]
fn the_static_path_uses_the_wrl_palette() {
    let mut palette = [[0u8, 0, 0, 255]; PALETTE_COLORS];
    palette[96] = [200, 10, 10, 255];

    let mut tiles = vec![0u8; TILE_PIXELS];
    tiles[0] = 96;

    let atlas = atlas_with_one_tile(tiles, palette);
    let mut frame = RgbaBuffer::new(1, 1);

    assert_eq!(
        atlas.render_tile_into(
            &mut frame,
            (0, 0),
            crate::buffer::PixelRect::new(0, 0, 1, 1)
        ),
        1
    );
    assert_eq!(frame.get(0, 0), Some(Rgba::rgb(200, 10, 10)));
}
