//! Manual gate of the GPU anti-aliasing and factory-light glow passes and the
//! performance bench (`max-brh-docs/development/gpu-aa-design.md`,
//! `bloom-design.md`, `profiling.md`).
//!
//! `nextest` runs headless and without a device, so the shader passes themselves
//! cannot be part of the automated suite: this example is the **synthetic test**
//! of the gate. It draws hard-edged geometry at the render resolution of `S = 2`
//! (1-pixel stripes, a 45° line, a circle, flat colour blocks) and a synthetic
//! factory (2×2/4×4 light blocks of the two emissive colours, smoke-grey blocks
//! and a large warm block of the body-duplicate colour), presents it through
//! [`max_render::SdlWindow`] and toggles the modes with `F`/`G`:
//!
//! * `off` — the frame is uploaded by the Canvas path when the glow is off too,
//!   every edge is a hard black/white step and every flat block keeps its exact
//!   colour;
//! * `fxaa` — one GPU pass: the edges get intermediate grey levels, the flat
//!   blocks and the 1-pixel stripe pattern stay as they are;
//! * `smaa` — three GPU passes (edge detection, blending weights, neighborhood
//!   blending) with the reference `AreaTex`/`SearchTex` LUTs;
//! * `bloom` (`G`) — seven extra GPU passes around the AA chain: the two
//!   emissive masks at a quarter of the frame (factory lights + fuel strip, and
//!   the explosion/muzzle flashes), the two Gaussian blur pairs and the additive
//!   composite. Only the emissive blocks gain a halo: the smoke blocks, the flat
//!   areas and the background must stay untouched. `I`/`R` cycle the base
//!   strength and the base radius of `bloom-design.md` §4.
//!
//! Exit codes: `0` when every requested frame was presented (the whole GPU path
//! ran), `1` when the device, the shaders or the swapchain could not be used.
//!
//! # Frame A/B (mask regions)
//!
//! `--ab` runs the pixel gate of `bloom-design.md` §6 on the synthetic frame, or
//! on a real captured frame with `--frame <P6 PPM>` (the frame must be
//! `640·S × 480·S`). It checks that no colour-test hit outside its mask region
//! becomes a seed (the UI that used to glow), then presents the frame with the
//! glow off and on and requires **0** changed pixels outside the target zones
//! widened by the Gaussian support of their chain, and **0** darker pixels.
//!
//! # Performance bench
//!
//! `--bench` measures the output paths at `S = 2` and `S = 4`: the GPU reference
//! (upload + blit, no pass), FXAA (one pass), SMAA (three passes) and the glow
//! chain (seven passes) — alone, on top of FXAA and on top of SMAA. Every frame is
//! submitted with a fence and the CPU waits for it, and the swapchain runs with
//! `PresentMode::Immediate`, so the measured frame time is the real GPU + submit
//! cost, not the display refresh. A pass cost is the frame time difference to the
//! same cell without it; the numbers are fixed in
//! `max-brh-docs/development/profiling.md` (the glow gate is ≤ 0.5 ms at `S = 4`).
//!
//! ```sh
//! cargo run -p max_render --features sdl-from-source --example gpu_aa -- --frames 90
//! cargo run -p max_render --features sdl-from-source --example gpu_aa -- --aa smaa --bloom on
//! cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- --bench
//! # A/B of the glow: the same frame with and without it
//! cargo run -p max_render --features sdl-from-source --example gpu_aa -- --aa smaa --dump aa.ppm
//! cargo run -p max_render --features sdl-from-source --example gpu_aa -- --aa smaa --bloom on --dump bloom.ppm
//! # the same frame through the historical Canvas path, for the visual diff:
//! cargo run -p max_render --features sdl-from-source --example gpu_aa -- --aa off
//! # the mask-region A/B on the synthetic frame and on a real captured frame:
//! cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- --ab --scale 2
//! cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- --ab --scale 2 --frame real.ppm
//! # interactive: omit --frames, `F` toggles AA, `G` the glow, `I`/`R` its strength/radius
//! ```

use std::time::Instant;

use max_render::bloom::{
    BloomRegions, BloomSettings, BLOOM_INTENSITY_CHOICES, BLOOM_MASK_FACTORY, BLOOM_MASK_FLASH,
    BLOOM_RADIUS_CHOICES, BLOOM_RADIUS_MAX, BLOOM_RADIUS_MIN, DEFAULT_BLOOM_INTENSITY,
    DEFAULT_BLOOM_RADIUS,
};
use max_render::buffer::RgbaBuffer;
use max_render::gpu_adapter::{GpuAdapterClass, GpuAdapters};
use max_render::render_scale::{AaMode, RenderScale};
use max_render::sdl_window::{SdlWindow, WindowInput, WindowKey};
use max_render::{PixelRect, Rgba};

/// Logical frame size of the client (`S = 2` → a 1280×960 render frame).
const FRAME_WIDTH: u32 = 640;
const FRAME_HEIGHT: u32 = 480;
/// Presentation scale of the interactive probe.
const SCALE: RenderScale = RenderScale::Hd2;
/// Frames measured per bench cell after the warm-up.
const BENCH_FRAMES: u32 = 20;
/// Warm-up frames of a bench cell (device upload, pipeline cache, first frames).
const BENCH_WARMUP: u32 = 10;
/// AA chains recorded per measured frame: the chain cost is measured against the
/// upload of the same frame, so the GPU pass time is not lost in the upload.
const BENCH_REPEATS: u32 = 64;

fn main() {
    let mut frames = 0u32;
    let mut aa = AaMode::Fxaa;
    let mut adapter = GpuAdapterClass::HighPerformance;
    let mut bench = false;
    let mut scale = u32::from(SCALE.scale());
    let mut dump: Option<String> = None;
    // Real-frame manual gate: a captured P6 PPM replaces the synthetic frame;
    // `--ab` runs the pixel A/B of the glow against the mask regions.
    let mut frame_path: Option<String> = None;
    let mut frame_ab = false;
    // The factory-light glow of `bloom-design.md`: off by default (the launch
    // default of the game), `--bloom on` exercises the chain.
    let mut bloom = BloomSettings::off();
    let mut args = std::env::args().skip(1);

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--frames" => {
                frames = args
                    .next()
                    .and_then(|value| value.parse::<u32>().ok())
                    .unwrap_or(0);
            }
            "--dump" => {
                dump = Some(args.next().unwrap_or_else(|| "gpu_aa.ppm".to_string()));
            }
            "--frame" => {
                frame_path = Some(args.next().unwrap_or_default());
            }
            "--ab" => frame_ab = true,
            "--aa" => {
                let value = args.next().unwrap_or_else(|| "fxaa".to_string());

                aa = match AaMode::parse_flag(&value) {
                    Ok(aa) => aa,
                    Err(error) => {
                        eprintln!("gpu_aa: {error}");

                        std::process::exit(2);
                    }
                };
            }
            "--bloom" => {
                let value = args.next().unwrap_or_else(|| "on".to_string());

                match BloomSettings::parse_flag(&value) {
                    Ok(enabled) => bloom = bloom.with_enabled(enabled),
                    Err(error) => {
                        eprintln!("gpu_aa: {error}");

                        std::process::exit(2);
                    }
                }
            }
            "--bloom-intensity" => {
                let value = args.next().unwrap_or_default();

                match value
                    .parse::<u8>()
                    .ok()
                    .and_then(|percent| BloomSettings::on(percent, bloom.radius))
                {
                    Some(settings) => bloom = settings,
                    None => {
                        eprintln!("gpu_aa: --bloom-intensity expects 0..=100, got {value}");

                        std::process::exit(2);
                    }
                }
            }
            "--bloom-radius" => {
                let value = args.next().unwrap_or_default();

                match value
                    .parse::<u8>()
                    .ok()
                    .and_then(|radius| BloomSettings::on(bloom.intensity_percent, radius))
                {
                    Some(settings) => bloom = settings,
                    None => {
                        eprintln!("gpu_aa: --bloom-radius expects 1..=4, got {value}");

                        std::process::exit(2);
                    }
                }
            }
            "--scale" => {
                let value = args.next().unwrap_or_default();

                scale = match value.parse::<u32>() {
                    Ok(scale) if RenderScale::from_scale(scale).is_some() => scale,
                    _ => {
                        eprintln!("gpu_aa: --scale expects 1, 2 or 4, got {value}");

                        std::process::exit(2);
                    }
                };
            }
            "--adapter" => {
                let value = args.next().unwrap_or_else(|| "high".to_string());

                adapter = match GpuAdapterClass::parse(&value) {
                    Some(adapter) => adapter,
                    None => {
                        eprintln!(
                            "gpu_aa: --adapter expects high-performance or low-power, got {value}"
                        );

                        std::process::exit(2);
                    }
                };
            }
            "--bench" => bench = true,
            other => {
                eprintln!("gpu_aa: неизвестная опция {other}");

                std::process::exit(2);
            }
        }
    }

    let result = if frame_ab {
        run_frame_ab(frame_path.as_deref(), adapter, scale)
    } else if bench {
        run_bench()
    } else if let Some(path) = dump {
        run_dump(&path, aa, bloom, adapter, scale, frame_path.as_deref())
    } else {
        run(frames, aa, bloom, adapter, scale, frame_path.as_deref())
    };

    if let Err(error) = result {
        eprintln!("gpu_aa: {error}");

        std::process::exit(1);
    }
}

fn run(
    frames: u32,
    start: AaMode,
    bloom_start: BloomSettings,
    adapter: GpuAdapterClass,
    scale: u32,
    frame_path: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    let render_scale = RenderScale::from_scale(scale).ok_or("unsupported scale")?;
    let mut window = SdlWindow::new_with_render_scale(
        "M.A.X. GPU probe (F — AA, G — glow, I/R — strength/radius)",
        FRAME_WIDTH,
        FRAME_HEIGHT,
        render_scale,
        Some(1),
    )
    .map_err(|error| error.to_string())?;

    window.set_gpu_adapter(adapter);
    let mut aa = if render_scale.is_hd() {
        start
    } else {
        AaMode::Off
    };
    let mut bloom = bloom_start.for_scale(render_scale);

    window.set_aa(aa);
    window.set_bloom(bloom);

    let frame = frame_source(frame_path, scale)?;
    let mut presented = 0u32;

    println!(
        "gpu_aa: кадр {}x{}, сглаживание {}, свечение {} (F — AA, G — свечение, \
         I — сила, R — радиус, Esc — выход)",
        frame.width(),
        frame.height(),
        aa.label(),
        bloom.label()
    );

    match window.probe_gpu_adapters() {
        Ok(adapters) => print_adapters(&adapters, adapter),
        Err(error) => eprintln!("gpu_aa: адаптеры недоступны: {error}"),
    }

    loop {
        let (running, events) = window.poll_input();

        if !running {
            break;
        }

        for event in events {
            match event {
                WindowInput::Key(WindowKey::Escape) => return Ok(()),
                WindowInput::Key(WindowKey::Char('f')) | WindowInput::Key(WindowKey::Char('F')) => {
                    aa = match aa {
                        AaMode::Off => AaMode::Fxaa,
                        AaMode::Fxaa => AaMode::Smaa,
                        AaMode::Smaa => AaMode::Off,
                    };
                    window.set_aa(aa);
                    println!("gpu_aa: сглаживание {}", window.aa().label());
                }
                WindowInput::Key(WindowKey::Char('g')) | WindowInput::Key(WindowKey::Char('G')) => {
                    bloom = bloom.with_enabled(!bloom.enabled);
                    window.set_bloom(bloom);
                    println!("gpu_aa: свечение {}", window.bloom().label());
                }
                WindowInput::Key(WindowKey::Char('i')) | WindowInput::Key(WindowKey::Char('I')) => {
                    bloom = cycle_intensity(bloom, 1);
                    window.set_bloom(bloom);
                    println!(
                        "gpu_aa: сила свечения {}%",
                        window.bloom().intensity_percent
                    );
                }
                WindowInput::Key(WindowKey::Char('r')) | WindowInput::Key(WindowKey::Char('R')) => {
                    bloom = cycle_radius(bloom, 1);
                    window.set_bloom(bloom);
                    println!("gpu_aa: радиус свечения {}", window.bloom().radius);
                }
                _ => {}
            }
        }

        window.present(&frame).map_err(|error| error.to_string())?;
        presented += 1;

        if frames > 0 && presented >= frames {
            break;
        }
    }

    println!(
        "gpu_aa: OK, presented {presented} frames with {} / glow {} (effective {} / {})",
        aa.label(),
        bloom.label(),
        window.aa().label(),
        window.bloom().label()
    );

    if let Some(name) = window.gpu_adapter_name() {
        println!("gpu_aa: устройство создано на адаптере {name}");
    }

    Ok(())
}

/// The next strength of the dialog cells (`25/50/75/100 %`), wrapping around; a
/// value between the cells advances to the next cell above it.
fn cycle_intensity(bloom: BloomSettings, delta: i32) -> BloomSettings {
    let current = bloom.intensity_percent;
    let count = BLOOM_INTENSITY_CHOICES.len() as i32;
    let position = BLOOM_INTENSITY_CHOICES
        .iter()
        .position(|percent| *percent == current);
    let index = match position {
        Some(index) => (index as i32 + delta).rem_euclid(count) as usize,
        None if delta > 0 => BLOOM_INTENSITY_CHOICES
            .iter()
            .position(|percent| *percent > current)
            .unwrap_or(0),
        None => BLOOM_INTENSITY_CHOICES
            .iter()
            .rposition(|percent| *percent < current)
            .unwrap_or(BLOOM_INTENSITY_CHOICES.len() - 1),
    };

    BloomSettings {
        intensity_percent: BLOOM_INTENSITY_CHOICES[index],
        ..bloom
    }
}

/// The next radius of the dialog cells (`1..4`), wrapping around.
fn cycle_radius(bloom: BloomSettings, delta: i32) -> BloomSettings {
    let count = BLOOM_RADIUS_CHOICES.len() as i32;
    let index = BLOOM_RADIUS_CHOICES
        .iter()
        .position(|radius| *radius == bloom.radius)
        .unwrap_or(usize::from(DEFAULT_BLOOM_RADIUS - BLOOM_RADIUS_MIN));
    let next = (index as i32 + delta).rem_euclid(count) as usize;

    BloomSettings {
        radius: BLOOM_RADIUS_CHOICES[next].clamp(BLOOM_RADIUS_MIN, BLOOM_RADIUS_MAX),
        ..bloom
    }
}

/// Presents one synthetic frame in `aa`/`bloom` mode and dumps the final target
/// as a PPM.
///
/// The manual pixel gate: `--aa off` dumps the GPU **reference** frame (upload +
/// blit, no pass), `--aa fxaa`/`--aa smaa` the smoothed one, and `--bloom on`
/// the composite (the halo included). Comparing the files shows what the passes
/// changed: flat blocks must stay byte-identical, edges must gain intermediate
/// levels, and only the synthetic factory lights may gain a halo.
fn run_dump(
    path: &str,
    aa: AaMode,
    bloom: BloomSettings,
    adapter: GpuAdapterClass,
    scale: u32,
    frame_path: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    let render_scale = RenderScale::from_scale(scale).ok_or("unsupported scale")?;
    let mut window = SdlWindow::new_with_render_scale(
        "M.A.X. GPU probe (dump)",
        FRAME_WIDTH,
        FRAME_HEIGHT,
        render_scale,
        Some(1),
    )
    .map_err(|error| error.to_string())?;

    window.set_gpu_adapter(adapter);

    let reference = aa.is_off() && bloom.is_off();
    let bloom = bloom.for_scale(render_scale);
    // The reference dump also runs through the GPU device; only the passes are
    // skipped (`present_reference`).
    window.set_aa(if reference { AaMode::Fxaa } else { aa });
    window.set_bloom(bloom);

    let frame = frame_source(frame_path, scale)?;

    // Two frames: the first one claims the window and allocates the textures,
    // the second one is the frame that is read back.
    for _ in 0..2 {
        if reference {
            window
                .present_reference(&frame)
                .map_err(|error| error.to_string())?;
        } else {
            window.present(&frame).map_err(|error| error.to_string())?;
        }
    }

    let dumped = window
        .download_presented()
        .map_err(|error| error.to_string())?;
    write_ppm(path, &dumped)?;

    println!(
        "gpu_aa: dumped {}x{} ({}, glow {}) to {path}",
        dumped.width(),
        dumped.height(),
        aa.label(),
        bloom.label()
    );

    Ok(())
}

/// Writes an `RgbaBuffer` as a binary PPM (`P6`), for the pixel comparison.
fn write_ppm(path: &str, frame: &RgbaBuffer) -> Result<(), Box<dyn std::error::Error>> {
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

/// The frame of a gate run: the captured P6 PPM when `path` is given, the
/// synthetic gate frame otherwise. A real frame must be `640·S × 480·S`.
fn frame_source(path: Option<&str>, scale: u32) -> Result<RgbaBuffer, Box<dyn std::error::Error>> {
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
fn run_frame_ab(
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
            let colour_hit = (BloomSettings::is_emissive(rgb) && !in_map)
                || (BloomSettings::is_flash(rgb) && !in_map)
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

/// Prints the probed adapter names of both classes.
fn print_adapters(adapters: &GpuAdapters, selected: GpuAdapterClass) {
    if adapters.is_empty() {
        println!("gpu_aa: адаптеры Vulkan не найдены");

        return;
    }

    for class in GpuAdapterClass::ALL {
        let name = adapters
            .name_of(class)
            .unwrap_or("<нет адаптера этого класса>");
        let marker = if class == selected {
            " (выбран)"
        } else {
            ""
        };

        println!("gpu_aa: адаптер {} = {name}{marker}", class.label());
    }
}

/// The measured cell of the AA table: median frame time.
#[derive(Debug, Clone, Copy, Default)]
struct Cell {
    median_ms: f64,
}

/// Measures one output path at one render scale, offscreen and fence-waited.
///
/// The window is only used to claim the GPU device: a presented frame is
/// throttled by the desktop compositor to the display refresh rate, which would
/// hide the pass cost. `reference` skips every pass (upload + submit only), so
/// the difference is the cost of the chain of that cell. This is the method of
/// the AA table of `profiling.md` (§ "Бенч AA") and it is kept unchanged, so the
/// documented numbers stay reproducible; the glow table uses [`bench_chain`],
/// which excludes the upload of the frame and is stable against GPU clock drift.
fn bench_cell(
    scale: RenderScale,
    aa: AaMode,
    bloom: BloomSettings,
    reference: bool,
    adapter: GpuAdapterClass,
) -> Result<Cell, Box<dyn std::error::Error>> {
    let repeats = if reference { 1 } else { BENCH_REPEATS };

    let mut window = SdlWindow::new_with_render_scale(
        "M.A.X. GPU bench",
        FRAME_WIDTH,
        FRAME_HEIGHT,
        scale,
        Some(1),
    )
    .map_err(|error| error.to_string())?;

    window.set_gpu_adapter(adapter);
    // The reference cell also runs through the GPU device; only the passes are
    // skipped (`present_offscreen` with `reference = true`).
    window.set_aa(if reference { AaMode::Fxaa } else { aa });
    window.set_bloom(if reference {
        BloomSettings::off()
    } else {
        bloom.for_scale(scale)
    });
    window.set_bench_mode(true);

    let frame = synthetic_frame(FRAME_WIDTH * scale.scale(), FRAME_HEIGHT * scale.scale());

    for _ in 0..BENCH_WARMUP {
        window
            .present_offscreen(&frame, reference, repeats)
            .map_err(|error| error.to_string())?;
    }

    let mut times = Vec::with_capacity(BENCH_FRAMES as usize);

    for _ in 0..BENCH_FRAMES {
        let started = Instant::now();
        window
            .present_offscreen(&frame, reference, repeats)
            .map_err(|error| error.to_string())?;
        times.push(started.elapsed());
    }

    Ok(Cell {
        median_ms: median_ms(&times),
    })
}

/// The AA cells of one scale: the FXAA pass and the three-pass SMAA chain.
fn aa_cells() -> [(&'static str, AaMode); 2] {
    [("fxaa", AaMode::Fxaa), ("smaa", AaMode::Smaa)]
}

/// The median of a set of frame times, in milliseconds.
fn median_ms(times: &[std::time::Duration]) -> f64 {
    let mut sorted = times.to_vec();
    sorted.sort();

    sorted[sorted.len() / 2].as_secs_f64() * 1000.0
}

/// One complete pass chain (AA and/or glow) per presented frame, in milliseconds.
///
/// The chain is recorded `BENCH_REPEATS` times inside a single `present_offscreen`
/// call, so the upload of the frame — the expensive, chain-independent part — is
/// the same term in both measurements and cancels in the difference:
///
/// ```text
/// chain_ms = (t(repeats = 64) - t(repeats = 1)) / (64 - 1)
/// ```
///
/// Both timings are taken back to back inside the same device and window, so the
/// GPU clock drift of a long bench (which dominates a plain difference of two
/// separate cells, upload included) cannot reach the number. `(Off, off)` runs no
/// pass at all — that cell is the Canvas path — and is reported as `0`.
fn bench_chain(
    scale: RenderScale,
    aa: AaMode,
    bloom: BloomSettings,
    adapter: GpuAdapterClass,
) -> Result<f64, Box<dyn std::error::Error>> {
    let bloom = bloom.for_scale(scale);

    if aa.is_off() && bloom.is_off() {
        return Ok(0.0);
    }

    let mut window = SdlWindow::new_with_render_scale(
        "M.A.X. GPU bench",
        FRAME_WIDTH,
        FRAME_HEIGHT,
        scale,
        Some(1),
    )
    .map_err(|error| error.to_string())?;

    window.set_gpu_adapter(adapter);
    window.set_aa(aa);
    window.set_bloom(bloom);
    window.set_bench_mode(true);

    let frame = synthetic_frame(FRAME_WIDTH * scale.scale(), FRAME_HEIGHT * scale.scale());

    for _ in 0..BENCH_WARMUP {
        window
            .present_offscreen(&frame, false, 1)
            .map_err(|error| error.to_string())?;
        window
            .present_offscreen(&frame, false, BENCH_REPEATS)
            .map_err(|error| error.to_string())?;
    }

    let mut single = Vec::with_capacity(BENCH_FRAMES as usize);
    let mut repeated = Vec::with_capacity(BENCH_FRAMES as usize);

    for _ in 0..BENCH_FRAMES {
        let started = Instant::now();
        window
            .present_offscreen(&frame, false, 1)
            .map_err(|error| error.to_string())?;
        single.push(started.elapsed());

        let started = Instant::now();
        window
            .present_offscreen(&frame, false, BENCH_REPEATS)
            .map_err(|error| error.to_string())?;
        repeated.push(started.elapsed());
    }

    let chains = f64::from(BENCH_REPEATS - 1);

    Ok(((median_ms(&repeated) - median_ms(&single)) / chains).max(0.0))
}

/// The glow cells of one scale, each anchored on another AA mode: the glow cost
/// is the difference between a cell and the same mode without it, so the AA
/// chain and the glow chain do not have to be attributed to each other.
fn bloom_cells() -> [(&'static str, AaMode, BloomSettings); 5] {
    let documented = BloomSettings::on(DEFAULT_BLOOM_INTENSITY, DEFAULT_BLOOM_RADIUS)
        .expect("the documented defaults are in range");
    let widest = BloomSettings::on(100, BLOOM_RADIUS_MAX).expect("in range");
    let flash_worst = documented
        .with_flash(100, BLOOM_RADIUS_MAX)
        .and_then(|settings| settings.with_fuel(100))
        .expect("in range");

    [
        ("off + bloom", AaMode::Off, documented),
        ("fxaa + bloom", AaMode::Fxaa, documented),
        ("smaa + bloom", AaMode::Smaa, documented),
        ("smaa + bloom (base worst case)", AaMode::Smaa, widest),
        (
            "smaa + bloom (flash/fuel worst case)",
            AaMode::Smaa,
            flash_worst,
        ),
    ]
}

fn run_bench() -> Result<(), Box<dyn std::error::Error>> {
    println!(
        "gpu_aa bench: synthetic {FRAME_WIDTH}x{FRAME_HEIGHT} frame, {BENCH_FRAMES} frames/cell, \
         {BENCH_REPEATS} chains per frame, offscreen + fence wait"
    );

    if let Ok(adapters) = max_render::GpuPresenter::probe_adapters() {
        print_adapters(&adapters, GpuAdapterClass::HighPerformance);
    }

    // The AA table of `profiling.md` § "Бенч AA": unchanged method, so the
    // documented numbers stay reproducible.
    println!("| S | mode | frame ms | AA chain ms | AA % | frame fps | pass ms |");
    println!("|---|---|---|---|---|---|---|");

    for scale in [RenderScale::Hd2, RenderScale::Hd4] {
        let reference = match bench_cell(
            scale,
            AaMode::Off,
            BloomSettings::off(),
            true,
            GpuAdapterClass::HighPerformance,
        ) {
            Ok(cell) => cell,
            Err(error) => {
                println!("| {} | off | FAILED: {error} | | | | |", scale.scale());

                continue;
            }
        };

        for (label, aa) in aa_cells() {
            match bench_cell(
                scale,
                aa,
                BloomSettings::off(),
                false,
                GpuAdapterClass::HighPerformance,
            ) {
                Ok(cell) => {
                    // One measured frame = upload + BENCH_REPEATS chains; the
                    // reference frame is the same upload without a chain.
                    let chains_ms = (cell.median_ms - reference.median_ms).max(0.0);
                    let chain_ms = chains_ms / f64::from(BENCH_REPEATS);
                    let frame_ms = reference.median_ms + chain_ms;
                    let pass_ms = chain_ms
                        / f64::from(if aa == AaMode::Smaa {
                            max_render::SMAA_PASSES
                        } else {
                            1
                        });

                    println!(
                        "| {} | {label} | {:.3} | {:.4} | {:.1}% | {:.1} | {:.4} |",
                        scale.scale(),
                        frame_ms,
                        chain_ms,
                        if frame_ms > 0.0 {
                            chain_ms / frame_ms * 100.0
                        } else {
                            0.0
                        },
                        if frame_ms > 0.0 {
                            1000.0 / frame_ms
                        } else {
                            0.0
                        },
                        pass_ms
                    );
                }
                Err(error) => {
                    println!("| {} | {label} | FAILED: {error} | | | | |", scale.scale());
                }
            }
        }
    }

    println!(
        "note: `frame ms` = upload + one AA chain (the output path of the game), `AA chain ms` = \
         the whole chain, `pass ms` = one pass of it"
    );

    // The glow, measured against the same AA mode without it (`bloom-design.md`
    // §5.1: the chain must stay within 0.5 ms at S = 4). [`bench_chain`] keeps
    // the upload of the frame out of the number, so the small chain does not drown
    // in the drift of a multi-second bench.
    println!();
    println!(
        "| S | cell | base radius/intensity | flash radius/intensity | fuel % | glow chain ms | \
         per pass ms | budget, % of 0.5 ms |"
    );
    println!("|---|---|---|---|---|---|---|---|");

    for scale in [RenderScale::Hd2, RenderScale::Hd4] {
        for (label, aa, bloom) in bloom_cells() {
            let with = bench_chain(scale, aa, bloom, GpuAdapterClass::HighPerformance);
            let without = bench_chain(
                scale,
                aa,
                BloomSettings::off(),
                GpuAdapterClass::HighPerformance,
            );

            match (with, without) {
                (Ok(with), Ok(without)) => {
                    let glow_ms = (with - without).max(0.0);

                    println!(
                        "| {} | {label} | {} / {}% | {} / {}% | {}% | {glow_ms:.4} | {:.4} | \
                         {:.1}% |",
                        scale.scale(),
                        bloom.radius,
                        bloom.intensity_percent,
                        bloom.flash_radius,
                        bloom.flash_intensity_percent,
                        bloom.fuel_intensity_percent,
                        glow_ms / f64::from(max_render::BLOOM_PASSES),
                        glow_ms / 0.5 * 100.0
                    );
                }
                (Err(error), _) | (_, Err(error)) => {
                    println!(
                        "| {} | {label} | FAILED: {error} | | | | | |",
                        scale.scale()
                    );
                }
            }
        }
    }

    println!(
        "note: the glow cells are the same AA mode with the effect on and off; the gate is a glow \
         chain <= 0.5 ms at S = 4 (the documented defaults and the base/flash worst cases)"
    );

    Ok(())
}

/// Hard-edged geometry: flat areas, a 1-pixel stripe block, a 45° line, a
/// circle and an axis-aligned bar.
fn synthetic_frame(width: u32, height: u32) -> RgbaBuffer {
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
