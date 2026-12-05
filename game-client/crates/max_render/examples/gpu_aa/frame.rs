//! The frames of the gate: the synthetic hard-edged frame with its factory, the
//! frame source and the PPM reader/writer.
//!
//! Split from `gpu_aa` under HR-2.2; behaviour-neutral.

use super::*;

use max_render::buffer::RgbaBuffer;
use max_render::Rgba;

/// The frame of a gate run: the captured P6 PPM when `path` is given, the
/// synthetic gate frame otherwise. A real frame must be `640·S × 480·S`.
pub(crate) fn frame_source(
    path: Option<&str>,
    scale: u32,
) -> Result<RgbaBuffer, Box<dyn std::error::Error>> {
    match path {
        None => Ok(synthetic_frame(FRAME_WIDTH * scale, FRAME_HEIGHT * scale)),
        Some(path) => {
            let frame = read_ppm(path)?;
            let expected = (FRAME_WIDTH * scale, FRAME_HEIGHT * scale);

            if (frame.width(), frame.height()) != expected {
                return Err(format!(
                    "{path}: {}x{}, expected {}x{} (S = {scale})",
                    frame.width(),
                    frame.height(),
                    expected.0,
                    expected.1
                )
                .into());
            }

            Ok(frame)
        }
    }
}

/// Reads a binary PPM (`P6`, maxval 255) into an opaque RGBA frame.
fn read_ppm(path: &str) -> Result<RgbaBuffer, Box<dyn std::error::Error>> {
    let data = std::fs::read(path)?;

    if data.len() < 2 || &data[..2] != b"P6" {
        return Err(format!("{path}: not a binary PPM (P6)").into());
    }

    let mut fields = Vec::new();
    let mut offset = 2;

    while fields.len() < 3 {
        while offset < data.len() && data[offset].is_ascii_whitespace() {
            offset += 1;
        }

        let start = offset;

        while offset < data.len() && !data[offset].is_ascii_whitespace() {
            offset += 1;
        }

        fields.push(
            std::str::from_utf8(&data[start..offset])
                .map_err(|_| format!("{path}: bad PPM header"))?
                .parse::<u32>()
                .map_err(|_| format!("{path}: bad PPM header"))?,
        );
    }

    // One whitespace byte separates the header from the raster.
    offset += 1;

    let (width, height, max) = (fields[0], fields[1], fields[2]);

    if max != 255 {
        return Err(format!("{path}: PPM maxval {max}, expected 255").into());
    }

    let bytes = width as usize * height as usize * 3;
    let pixels = data
        .get(offset..offset + bytes)
        .ok_or_else(|| format!("{path}: truncated PPM"))?;
    let mut rgba = Vec::with_capacity(bytes / 3 * 4);

    for rgb in pixels.chunks_exact(3) {
        rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }

    RgbaBuffer::from_pixels(width, height, rgba).ok_or_else(|| format!("{path}: bad size").into())
}

/// Writes an `RgbaBuffer` as a binary PPM (`P6`), for the pixel comparison.
pub(crate) fn write_ppm(path: &str, frame: &RgbaBuffer) -> Result<(), Box<dyn std::error::Error>> {
    use std::io::Write;

    let mut file = std::fs::File::create(path)?;
    write!(file, "P6\n{} {}\n255\n", frame.width(), frame.height())?;

    let mut rgb = Vec::with_capacity(frame.width() as usize * frame.height() as usize * 3);
    for pixel in frame.pixels().chunks_exact(4) {
        rgb.extend_from_slice(&pixel[..3]);
    }

    file.write_all(&rgb)?;

    Ok(())
}

/// Hard-edged geometry: flat areas, a 1-pixel stripe block, a 45° line, a
/// circle and an axis-aligned bar.
pub(crate) fn synthetic_frame(width: u32, height: u32) -> RgbaBuffer {
    let mut frame = RgbaBuffer::filled(width, height, Rgba::rgb(24, 24, 32));
    let white = Rgba::rgb(240, 240, 240);
    let accent = Rgba::rgb(200, 40, 40);
    let scale = width / FRAME_WIDTH;

    // Flat blocks: anti-aliasing must not touch their interior.
    frame.fill_rect(
        max_render::PixelRect::new(0, 0, (48 * scale) as i32, (48 * scale) as i32),
        white,
    );
    frame.fill_rect(
        max_render::PixelRect::new(
            (width - 48 * scale) as i32,
            0,
            (48 * scale) as i32,
            (48 * scale) as i32,
        ),
        accent,
    );

    // 1-pixel vertical stripes at render resolution: the hardest case for the
    // edge detection — the pattern is not flat, so it must be smoothed.
    for x in (0..(160 * scale)).step_by(2) {
        for y in (64 * scale)..(160 * scale) {
            frame.set(x as i32, y as i32, white);
        }
    }

    // A 45° line: the staircase the passes are meant to smooth.
    for step in 0..(200 * scale) {
        let x = 200 * scale + step;

        for thickness in 0..scale {
            frame.set((x + thickness) as i32, (64 * scale + step) as i32, white);
        }
    }

    // A circle: curved edges are where a 1-pixel staircase is visible.
    let (cx, cy) = (320 * scale as i32, 240 * scale as i32);
    let radius = 90 * scale as i32;

    for y in (cy - radius)..(cy + radius) {
        for x in (cx - radius)..(cx + radius) {
            let dx = x - cx;
            let dy = y - cy;

            if dx * dx + dy * dy <= radius * radius {
                frame.set(x, y, white);
            }
        }
    }

    // An axis-aligned bar: a long straight edge with a single-pixel step.
    frame.fill_rect(
        max_render::PixelRect::new(
            (40 * scale) as i32,
            (400 * scale) as i32,
            (240 * scale) as i32,
            (24 * scale) as i32,
        ),
        accent,
    );

    draw_synthetic_factory(&mut frame, scale);

    frame
}

/// The synthetic factory of the glow gate (`bloom-design.md` §6, manual gate).
///
/// One logical pixel of a factory light is a `2×2` (`S = 2`) or `4×4` (`S = 4`)
/// block of render pixels, so the blocks are drawn at exactly that size:
///
/// * a row of orange lights (180,100,0) and teal windows (20,96,132) — the two
///   emissive colours of the palette cycles 21-24 / 17-20 — inside `MAIN_MAP`;
/// * a row of smoke-grey blocks (the 25-30 range) that must **not** glow;
/// * one large warm block of the body-duplicate colour (180,100,0 = slot 249):
///   the known false positive of `bloom-design.md` §2.4, drawn on purpose so the
///   A/B of the manual gate shows its scale;
/// * the flash and fuel targets inside their regions, and UI decoys of the
///   measured runtime colours outside the regions (`bloom-design.md` §2.5):
///   the chrome highlight (255,255,147), the portrait fuel green (131,187,27)
///   and the portrait teal (23,99,135) must stay without a halo.
fn draw_synthetic_factory(frame: &mut RgbaBuffer, scale: u32) {
    let scale = scale.max(1);
    let light = |rgb: [u8; 3]| Rgba::rgb(rgb[0], rgb[1], rgb[2]);
    let fire = light(max_render::BLOOM_FIRE_RGB);
    let teal = light(max_render::BLOOM_TEAL_RGB);
    let wall = Rgba::rgb(64, 64, 64);

    // The wall the lights are mounted on: a flat grey area that the mask must
    // leave alone.
    frame.fill_rect(
        max_render::PixelRect::new(
            (32 * scale) as i32,
            (300 * scale) as i32,
            (400 * scale) as i32,
            (24 * scale) as i32,
        ),
        wall,
    );

    // Lights at the size of one logical pixel each (`2×2`/`4×4` render pixels),
    // spaced two logical pixels apart. They sit inside `MAIN_MAP`: the region
    // gate only lets factory lights glow there (`bloom-design.md` §2.5).
    for index in 0..8 {
        let x = (200 + index * 8) * scale;
        let color = if index % 2 == 0 { fire } else { teal };

        frame.fill_rect(
            max_render::PixelRect::new(x as i32, (306 * scale) as i32, scale as i32, scale as i32),
            color,
        );
    }

    // The smoke range of the palette (cycles 25-30): grey, never emissive.
    for (index, shade) in [48u8, 60, 72, 84].iter().enumerate() {
        let color = light([*shade, *shade, *shade]);

        frame.fill_rect(
            max_render::PixelRect::new(
                ((320 + index as u32 * 12) * scale) as i32,
                (306 * scale) as i32,
                scale as i32,
                scale as i32,
            ),
            color,
        );
    }

    // The flash class (`bloom-design.md` §2.3): the measured explosion/muzzle
    // colours get the larger, intensive halo.
    for (index, rgb) in [
        max_render::BLOOM_FLASH_YELLOW_RGB,
        max_render::BLOOM_FLASH_ORANGE_RGB,
    ]
    .iter()
    .enumerate()
    {
        frame.fill_rect(
            max_render::PixelRect::new(
                ((200 + index as u32 * 160) * scale) as i32,
                (314 * scale) as i32,
                scale as i32,
                scale as i32,
            ),
            light(*rgb),
        );
    }

    // The fuel class: the measured bright greens of `BARFUEL`/`VERTFUEL`/
    // `SMBRFUEL` get the modest green halo (the composite tints them with
    // `BLOOM_FUEL_RGB`). Two blocks sit in the cargo bar, one in the X-FER bar —
    // the only places a fuel strip may glow (`bloom-design.md` §2.5), so the
    // region gate keeps all three as targets.
    for (rgb, x, y) in [
        (max_render::BLOOM_FUEL_RGB, 424, 330),
        (max_render::BLOOM_FUEL_MID_RGB, 432, 330),
        (max_render::BLOOM_FUEL_HIGHLIGHT_RGB, 450, 255),
    ] {
        frame.fill_rect(
            max_render::PixelRect::new(
                x * scale as i32,
                y * scale as i32,
                scale as i32,
                scale as i32,
            ),
            light(rgb),
        );
    }

    // UI decoys outside the target zones: the measured collisions of the real
    // frame — the chrome highlight is the pale-yellow flash `+3`, the portrait
    // specks are the fuel/teal palette slots `+3`. With the regions on they
    // must stay without a halo (no seed), although the colour test alone would
    // catch them (`bloom-design.md` §2.5).
    for (x, y, rgb) in [
        (632, 300, [255, 255, 147]),
        (60, 360, [131, 187, 27]),
        (60, 380, [23, 99, 135]),
    ] {
        frame.fill_rect(
            max_render::PixelRect::new(
                x * scale as i32,
                y * scale as i32,
                scale as i32,
                scale as i32,
            ),
            light(rgb),
        );
    }

    // The body duplicate: a large block of exactly the lamp colour. The colour
    // mask cannot tell it from a light, so it glows statically — the known
    // `bloom-design.md` §2.4 case, kept visible for the A/B gate.
    frame.fill_rect(
        max_render::PixelRect::new(
            (300 * scale) as i32,
            (330 * scale) as i32,
            (60 * scale) as i32,
            (30 * scale) as i32,
        ),
        fire,
    );

    // A second wall strip below the duplicate, so its halo has flat ground to
    // show against.
    frame.fill_rect(
        max_render::PixelRect::new(
            (300 * scale) as i32,
            (360 * scale) as i32,
            (60 * scale) as i32,
            (10 * scale) as i32,
        ),
        wall,
    );
}
