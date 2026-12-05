//! The mask-region A/B gate of the glow: the pure mask check and the GPU chain
//! comparison of one frame.
//!
//! Split from `gpu_aa` under HR-2.2; behaviour-neutral.

use super::*;

use max_render::bloom::{
    BloomRegions, BloomSettings, BLOOM_MASK_FACTORY, BLOOM_MASK_FLASH, DEFAULT_BLOOM_INTENSITY,
    DEFAULT_BLOOM_RADIUS,
};
use max_render::render_scale::AaMode;
use max_render::sdl_window::SdlWindow;
use max_render::PixelRect;

/// Widens a logical rect by `margin` pixels on every side.
fn expand(rect: PixelRect, margin: i32) -> PixelRect {
    PixelRect::new(
        rect.ulx - margin,
        rect.uly - margin,
        rect.width + margin * 2,
        rect.height + margin * 2,
    )
}

/// Reach of the Gaussian of `radius` in logical pixels: the quarter-texel tap
/// support (`ceil(3σ)`), converted back to source and logical pixels, plus one
/// quarter texel for the bilinear upscale of the composite.
fn halo_support(radius: u8, scale: u32) -> i32 {
    let sigma = BloomSettings::sigma_of(radius, scale);
    let half = (3.0 * sigma).ceil() as i32;

    ((half + 1) * 4 + scale as i32 - 1) / scale as i32
}

/// Real-frame manual gate (`bloom-design.md` §6.1): the glow must not change a
/// single pixel outside the target zones of the mask.
///
/// With `--frame`, the frame is a **real captured in-game frame** (P6 PPM);
/// without it the synthetic gate frame is used, which has targets in every
/// class and UI decoys outside the regions. Two checks run:
///
/// 1. the pure mask of [`BloomSettings::is_mask_hit`] over every pixel: no
///    colour-test hit outside its region may become a mask seed, and the number
///    of colour hits that the region gate rejects is reported (this is the UI
///    that used to seed the chain on the real frame);
/// 2. the real GPU chain: the frame is presented with the glow **off** and
///    **on**, and a changed pixel may only be inside the target rectangles
///    widened by the Gaussian support of their chain; no pixel may become
///    darker (the composite is additive).
pub(crate) fn run_frame_ab(
    path: Option<&str>,
    adapter: GpuAdapterClass,
    scale: u32,
) -> Result<(), Box<dyn std::error::Error>> {
    let render_scale = RenderScale::from_scale(scale).ok_or("unsupported scale")?;
    let source = frame_source(path, scale)?;
    let regions = BloomRegions::documented();
    let bloom = BloomSettings::on(DEFAULT_BLOOM_INTENSITY, DEFAULT_BLOOM_RADIUS)
        .ok_or("the documented defaults are in range")?
        .for_scale(render_scale);
    let step = i32::try_from(scale)?;

    // 1. The pure mask gate and the diagnostic of the old colour-only test.
    let mut seeds = [0u32; 3]; // factory, flash, fuel
    let mut colour_hits_outside = 0u32;

    for y in 0..source.height() as i32 {
        for x in 0..source.width() as i32 {
            let offset = (y as usize * source.width() as usize + x as usize) * 4;
            let pixel = &source.pixels()[offset..offset + 3];
            let rgb = [pixel[0], pixel[1], pixel[2]];
            let (lx, ly) = (x / step, y / step);

            if BloomSettings::is_mask_hit(BLOOM_MASK_FACTORY, rgb, lx, ly, &regions) {
                if BloomSettings::is_fuel(rgb) {
                    seeds[2] += 1;
                } else {
                    seeds[0] += 1;
                }
            }
            if BloomSettings::is_mask_hit(BLOOM_MASK_FLASH, rgb, lx, ly, &regions) {
                seeds[1] += 1;
            }

            let in_map = regions.contains_map(lx, ly);
            let in_fuel = regions.contains_fuel(lx, ly);
            let colour_hit = ((BloomSettings::is_emissive(rgb) || BloomSettings::is_flash(rgb))
                && !in_map)
                || (BloomSettings::is_fuel(rgb) && !in_fuel);

            if colour_hit {
                colour_hits_outside += 1;
            }
        }
    }

    println!(
        "gpu_aa --ab: {} ({}x{}, S = {scale})",
        path.unwrap_or("synthetic gate frame"),
        source.width(),
        source.height()
    );
    println!(
        "  mask seeds: factory {}, flash {}, fuel {}",
        seeds[0], seeds[1], seeds[2]
    );
    println!(
        "  colour-test hits outside the regions (the UI the gate keeps out): {colour_hits_outside}"
    );

    // 2. The real chain: reference (upload + blit) vs the glow composite.
    let mut window = SdlWindow::new_with_render_scale(
        "M.A.X. GPU probe (frame A/B)",
        FRAME_WIDTH,
        FRAME_HEIGHT,
        render_scale,
        Some(1),
    )
    .map_err(|error| error.to_string())?;

    window.set_gpu_adapter(adapter);
    window.set_aa(AaMode::Fxaa);
    window.set_bloom(BloomSettings::off());
    window
        .present_reference(&source)
        .map_err(|error| error.to_string())?;
    let reference = window
        .download_presented()
        .map_err(|error| error.to_string())?;

    window.set_aa(AaMode::Off);
    window.set_bloom(bloom);
    window.present(&source).map_err(|error| error.to_string())?;
    let glow = window
        .download_presented()
        .map_err(|error| error.to_string())?;

    if reference.width() != glow.width() || reference.height() != glow.height() {
        return Err("the reference and the glow frames have different sizes".into());
    }

    // A changed pixel is allowed only in a target zone widened by the support
    // of the chain that fills it: the map takes the larger of the two radii,
    // the fuel bars only the base one.
    let map_zone = expand(
        regions.map,
        halo_support(bloom.radius, scale).max(halo_support(bloom.flash_radius, scale)),
    );
    let fuel_margin = halo_support(bloom.radius, scale);
    let fuel_zones: Vec<PixelRect> = regions
        .fuel
        .iter()
        .map(|rect| expand(*rect, fuel_margin))
        .collect();

    let mut changed = 0u32;
    let mut outside = 0u32;
    let mut darker = 0u32;

    for y in 0..reference.height() as i32 {
        for x in 0..reference.width() as i32 {
            let offset = (y as usize * reference.width() as usize + x as usize) * 4;
            let before = &reference.pixels()[offset..offset + 4];
            let after = &glow.pixels()[offset..offset + 4];

            if before == after {
                continue;
            }

            changed += 1;

            if (after[0] < before[0]) || (after[1] < before[1]) || (after[2] < before[2]) {
                darker += 1;
            }

            let (lx, ly) = (x / step, y / step);
            let allowed =
                map_zone.contains(lx, ly) || fuel_zones.iter().any(|rect| rect.contains(lx, ly));

            if !allowed {
                outside += 1;
            }
        }
    }

    println!(
        "  changed pixels: {changed}; outside map/fuel (+halo support): {outside}; darker: {darker}"
    );

    let mut failures = Vec::new();

    if darker > 0 {
        failures.push(format!("{darker} pixels became darker"));
    }
    if outside > 0 {
        failures.push(format!("{outside} changed pixels outside the target zones"));
    }

    if failures.is_empty() {
        println!("RESULT: PASS");

        Ok(())
    } else {
        Err(format!("RESULT: FAIL: {}", failures.join("; ")).into())
    }
}
