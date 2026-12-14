//! The integer-zoom A/B gate (P5) and the fractional smoothing gate (P6).

use super::*;

use max_render::sdl_window::SdlWindow;

/// Opens a hidden GPU window, installs the scene textures and keeps the
/// offscreen render target ready for `present_sprites`.
pub(crate) fn open_window(
    scene: &Scene,
    adapter: GpuAdapterClass,
    bench: bool,
) -> Result<Option<SdlWindow>, Box<dyn std::error::Error>> {
    let mut window = match SdlWindow::new_with_render_scale(
        "M.A.X. GPU sprite pass gate",
        LOGICAL_WIDTH,
        LOGICAL_HEIGHT,
        scene.scale,
        Some(1),
    ) {
        Ok(window) => window,
        Err(error) => {
            println!("gpu_sprites: skipped (no SDL window: {error})");

            return Ok(None);
        }
    };

    window.set_gpu_adapter(adapter);
    window.set_aa(AaMode::Off);
    window.set_bloom(BloomSettings::off());
    window.set_sprite_upscale(scene.upscale);
    window.set_bench_mode(bench);

    if let Err(error) = window.preload_sprite_textures(&scene.sprites, scene) {
        println!("gpu_sprites: skipped (no GPU sprite backend: {error})");

        return Ok(None);
    }

    Ok(Some(window))
}

/// Presents the scene through the GPU sprite route and waits for the fence.
pub(crate) fn present_scene(
    window: &mut SdlWindow,
    scene: &Scene,
    frame: &RgbaBuffer,
) -> Result<(), Box<dyn std::error::Error>> {
    window
        .present_sprites(
            frame,
            &scene.under,
            &scene.over,
            &scene.sprites,
            (0, 0, scene.width, scene.height),
        )
        .map_err(|error| error.to_string().into())
}

/// Presents the scene once and downloads the final GPU frame.
pub(crate) fn render_gpu(
    scene: &Scene,
    adapter: GpuAdapterClass,
) -> Result<Option<RgbaBuffer>, Box<dyn std::error::Error>> {
    let Some(mut window) = open_window(scene, adapter, false)? else {
        return Ok(None);
    };
    let frame = RgbaBuffer::filled(scene.width, scene.height, Rgba::BLACK);

    present_scene(&mut window, scene, &frame)?;
    let downloaded = window
        .download_presented()
        .map_err(|error| error.to_string())?;

    Ok(Some(downloaded))
}

/// Runs the integer-zoom byte-for-byte A/B gate (P5).
pub(crate) fn run_integer(
    options: &Options,
    scene: &Scene,
) -> Result<(), Box<dyn std::error::Error>> {
    let Some(gpu) = render_gpu(scene, options.adapter)? else {
        return Ok(());
    };
    let mut cpu = RgbaBuffer::new(scene.width, scene.height);
    scene.render_cpu(&mut cpu);

    if (gpu.width(), gpu.height()) != (cpu.width(), cpu.height()) {
        return Err(format!(
            "P5 integer A/B failed: GPU frame {}×{}, CPU frame {}×{}",
            gpu.width(),
            gpu.height(),
            cpu.width(),
            cpu.height()
        )
        .into());
    }

    if options.upscale == SpriteUpscale::ScaleFx {
        return run_scalefx_integer(options, scene, &gpu, &cpu);
    }

    let diff = diff_frames(&gpu, &cpu);
    println!(
        "GPU-SPRITES P5 integer A/B: scale={} zoom={} units={} draws={} map={}x{} \
         pixels={} differing={} byte-exact={}",
        scene.scale.label(),
        scene.zoom,
        scene.units.len(),
        scene.sprites.len(),
        scene.width,
        scene.height,
        scene.width * scene.height,
        diff.pixels,
        diff.pixels == 0,
    );

    if let Some(path) = options.dump.as_deref() {
        write_ppm(path, &gpu)?;
        write_ppm(&companion_path(path, "cpu"), &cpu)?;
        println!("gpu_sprites: dumped GPU frame to {path} and CPU reference to the cpu companion");
    }

    if let Some(first) = diff.first {
        let (x, y, gpu_pixel, cpu_pixel) = first;
        return Err(format!(
            "P5 integer A/B failed: {count} pixels differ; first at ({x}, {y}): \
             GPU {gpu_pixel:?}, CPU {cpu_pixel:?}",
            count = diff.pixels
        )
        .into());
    }

    Ok(())
}

/// Runs the ScaleFX integer-zoom A/B gate (P2).
///
/// `cpu_scalefx` is the CPU reference built from `scalefx_index` upstream of
/// the palette LUT and the SDF field (`Scene::render_cpu`). The gate also
/// compares the GPU silhouette (`alpha`) with the ordinary nearest reference
/// and proves that the upscaler really changed at least one pixel.
fn run_scalefx_integer(
    options: &Options,
    scene: &Scene,
    gpu: &RgbaBuffer,
    cpu_scalefx: &RgbaBuffer,
) -> Result<(), Box<dyn std::error::Error>> {
    if !scene.zoom.is_multiple_of(64) || scene.zoom / 64 < 2 {
        return Err(format!(
            "P2 ScaleFX gate requires an integer zoom >= 128, got {}",
            scene.zoom
        )
        .into());
    }

    let diff = diff_frames(gpu, cpu_scalefx);
    let ordinary_scene = Scene::new(
        scene.scale,
        scene.zoom,
        scene.units.len(),
        SpriteUpscale::None,
    )
    .map_err(|error| -> Box<dyn std::error::Error> { error.into() })?;
    let mut ordinary = RgbaBuffer::new(scene.width, scene.height);
    ordinary_scene.render_cpu(&mut ordinary);
    let changed = diff_frames(gpu, &ordinary);

    // A transparent `under` layer leaves the sprite coverage in the frame's
    // alpha channel, where it can be compared with the nearest reference.
    let mut probe_scene = Scene::new(scene.scale, scene.zoom, scene.units.len(), scene.upscale)
        .map_err(|error| -> Box<dyn std::error::Error> { error.into() })?;
    probe_scene.under = RgbaBuffer::filled(scene.width, scene.height, Rgba::TRANSPARENT);
    let Some(gpu_alpha) = render_gpu(&probe_scene, options.adapter)? else {
        return Err("P2 ScaleFX gate failed: the alpha probe got no GPU frame".into());
    };
    let mut nearest_scene = Scene::new(
        scene.scale,
        scene.zoom,
        scene.units.len(),
        SpriteUpscale::None,
    )
    .map_err(|error| -> Box<dyn std::error::Error> { error.into() })?;
    nearest_scene.under = RgbaBuffer::filled(scene.width, scene.height, Rgba::TRANSPARENT);
    let mut nearest = RgbaBuffer::new(scene.width, scene.height);
    nearest_scene.render_cpu(&mut nearest);
    let alpha = alpha_diff(&gpu_alpha, &nearest);

    println!(
        "GPU-SPRITES P2 scalefx A/B: scale={} zoom={} units={} draws={} map={}x{} \
         pixels={} differing={} byte-exact={} changed_vs_ordinary={} alpha_mismatches={} \
         silhouette_equal={}",
        scene.scale.label(),
        scene.zoom,
        scene.units.len(),
        scene.sprites.len(),
        scene.width,
        scene.height,
        scene.width * scene.height,
        diff.pixels,
        diff.pixels == 0,
        changed.pixels,
        alpha.pixels,
        alpha.pixels == 0,
    );

    if let Some(directory) = options.png_dir.as_deref() {
        let directory =
            std::path::Path::new(directory).join(format!("scalefx-s{}", scene.scale.scale()));
        std::fs::create_dir_all(&directory)?;
        let ordinary_png = directory.join("ordinary.png");
        let scalefx_png = directory.join("scalefx.png");
        let diff_png = directory.join("diff.png");

        png::write_png(&ordinary_png.to_string_lossy(), &ordinary)?;
        png::write_png(&scalefx_png.to_string_lossy(), gpu)?;
        png::write_diff_png(&diff_png.to_string_lossy(), gpu, &ordinary)?;
        println!(
            "gpu_sprites: wrote ScaleFX A/B PNGs: {} (ordinary nearest), {} (GPU ScaleFX), \
             {} (amplified diff)",
            ordinary_png.display(),
            scalefx_png.display(),
            diff_png.display()
        );
    }

    if let Some(first) = diff.first {
        let (x, y, gpu_pixel, cpu_pixel) = first;
        return Err(format!(
            "P2 ScaleFX A/B failed: {count} pixels differ; first at ({x}, {y}): \
             GPU {gpu_pixel:?}, CPU scalefx {cpu_pixel:?}",
            count = diff.pixels
        )
        .into());
    }
    if changed.pixels == 0 {
        return Err("P2 ScaleFX A/B failed: the GPU frame equals the nearest reference".into());
    }
    if let Some((x, y, gpu_alpha, nearest_alpha)) = alpha.first {
        return Err(format!(
            "P2 ScaleFX silhouette failed: {count} alpha samples differ; first at ({x}, {y}): \
             GPU {gpu_alpha}, nearest {nearest_alpha}",
            count = alpha.pixels
        )
        .into());
    }

    Ok(())
}

/// Number of differing alpha samples and the first difference.
#[derive(Debug, Default)]
pub(crate) struct AlphaDiff {
    /// Count of differing alpha samples.
    pub(crate) pixels: u64,
    /// First difference: `(x, y, GPU alpha, reference alpha)`.
    pub(crate) first: Option<(u32, u32, u8, u8)>,
}

/// Alpha-channel comparison of two same-sized RGBA frames.
fn alpha_diff(gpu: &RgbaBuffer, reference: &RgbaBuffer) -> AlphaDiff {
    let mut diff = AlphaDiff::default();

    if gpu.width() != reference.width() || gpu.height() != reference.height() {
        diff.pixels = u64::MAX;
        return diff;
    }

    let width = gpu.width();

    for (index, (gpu_pixel, reference_pixel)) in gpu
        .pixels()
        .chunks_exact(4)
        .zip(reference.pixels().chunks_exact(4))
        .enumerate()
    {
        if gpu_pixel[3] != reference_pixel[3] {
            diff.pixels += 1;

            if diff.first.is_none() {
                diff.first = Some((
                    (index as u32) % width,
                    (index as u32) / width,
                    gpu_pixel[3],
                    reference_pixel[3],
                ));
            }
        }
    }

    diff
}

/// Runs the fractional-zoom smoothing gate (P6).
pub(crate) fn run_fractional(
    options: &Options,
    scene: &Scene,
) -> Result<(), Box<dyn std::error::Error>> {
    let Some(gpu) = render_gpu(scene, options.adapter)? else {
        return Ok(());
    };
    let mut cpu = RgbaBuffer::new(scene.width, scene.height);
    scene.render_cpu(&mut cpu);

    if (gpu.width(), gpu.height()) != (cpu.width(), cpu.height()) {
        return Err(format!(
            "P6 fractional gate failed: GPU frame {}×{}, CPU frame {}×{}",
            gpu.width(),
            gpu.height(),
            cpu.width(),
            cpu.height()
        )
        .into());
    }

    let band = scene.sdf_band_mask();
    let diff = diff_frames(&gpu, &cpu);

    let mut outside_band = 0_u64;

    for index in 0..(scene.width as usize * scene.height as usize) {
        if gpu.pixels()[index * 4..index * 4 + 4] != cpu.pixels()[index * 4..index * 4 + 4]
            && !band[index]
        {
            outside_band += 1;
        }
    }

    let band_pixels = band.iter().filter(|&&inside| inside).count() as u64;
    let (area_delta, partial_pixels, binary_pixels) = scene.area_check();

    let total_pixels = u64::from(scene.width) * u64::from(scene.height);
    println!(
        "GPU-SPRITES P6 fractional: scale={} zoom={} units={} pixels={total_pixels} \
         differing={} differing_pct={:.4} band_pixels={} outside_band={} \
         band_cap_source_texels=1 smooth_partial={partial_pixels} \
         binary_area={binary_pixels} area_delta={area_delta:.3}",
        scene.scale.label(),
        scene.zoom,
        scene.units.len(),
        diff.pixels,
        diff.pixels as f64 * 100.0 / total_pixels as f64,
        band_pixels,
        outside_band,
    );

    // P3 fractional guard: the upscaler must be a no-op at a fractional zoom.
    // The nearest-sampled colour of the 1:1 source map equals the nearest ×S
    // map at every fractional destination pixel, so the whole GPU frame must
    // be byte-identical to the same scene rendered with the upscaler off.
    if options.upscale != SpriteUpscale::None {
        let nearest_scene = Scene::new(
            scene.scale,
            scene.zoom,
            scene.units.len(),
            SpriteUpscale::None,
        )
        .map_err(|error| -> Box<dyn std::error::Error> { error.into() })?;
        let Some(nearest_gpu) = render_gpu(&nearest_scene, options.adapter)? else {
            return Err("P3 fractional gate failed: the nearest baseline got no GPU frame".into());
        };
        let noop = diff_frames(&gpu, &nearest_gpu);
        println!(
            "GPU-SPRITES P3 fractional upscale guard: upscale={} scale={} zoom={} \
             differing={} noop={}",
            options.upscale.label(),
            scene.scale.label(),
            scene.zoom,
            noop.pixels,
            noop.pixels == 0,
        );

        if let Some((x, y, upscaled_pixel, nearest_pixel)) = noop.first {
            return Err(format!(
                "P3 fractional gate failed: the upscaler changed a pixel at ({x}, {y}): \
                 upscaled {upscaled_pixel:?}, nearest {nearest_pixel:?}"
            )
            .into());
        }
    }

    if let Some(path) = options.dump.as_deref() {
        write_ppm(path, &gpu)?;
        write_ppm(&companion_path(path, "ordinary"), &cpu)?;
        println!(
            "gpu_sprites: dumped SDF frame to {path} and the ordinary draw to the ordinary companion"
        );
    }

    if let Some(directory) = options.png_dir.as_deref() {
        let directory = std::path::Path::new(directory);
        std::fs::create_dir_all(directory)?;
        let sdf = directory.join("sdf.png");
        let ordinary = directory.join("ordinary.png");
        let diff_png = directory.join("diff.png");

        png::write_png(&sdf.to_string_lossy(), &gpu)?;
        png::write_png(&ordinary.to_string_lossy(), &cpu)?;
        png::write_diff_png(&diff_png.to_string_lossy(), &gpu, &cpu)?;
        println!(
            "gpu_sprites: wrote A/B PNGs: {} (GPU SDF), {} (CPU ordinary), {} (amplified diff)",
            sdf.display(),
            ordinary.display(),
            diff_png.display()
        );
    }

    if diff.pixels == 0 {
        return Err(
            "P6 fractional gate failed: the smooth SDF path did not change any pixel".into(),
        );
    }
    if outside_band != 0 {
        return Err(format!(
            "P6 fractional gate failed: {outside_band} changed pixels lie outside the \
             one-source-texel SDF band"
        )
        .into());
    }
    if partial_pixels == 0 {
        return Err("P6 fractional gate failed: the SDF contract has no partial coverage".into());
    }
    if area_delta > partial_pixels as f64 + 1e-6 {
        return Err(format!(
            "P6 fractional gate failed: area delta {area_delta:.3} exceeds the partial-coverage \
             band {partial_pixels}"
        )
        .into());
    }

    Ok(())
}

/// Number of differing pixels and the first difference.
#[derive(Debug, Default)]
pub(crate) struct FrameDiff {
    /// Count of differing pixels.
    pub(crate) pixels: u64,
    /// First differing pixel: `(x, y, GPU, CPU)`.
    pub(crate) first: Option<(u32, u32, Rgba, Rgba)>,
}

/// Pixel comparison of two same-sized RGBA frames.
pub(crate) fn diff_frames(gpu: &RgbaBuffer, cpu: &RgbaBuffer) -> FrameDiff {
    let mut diff = FrameDiff::default();

    if gpu.width() != cpu.width() || gpu.height() != cpu.height() {
        diff.pixels = u64::MAX;
        return diff;
    }

    let width = gpu.width();

    for (index, (gpu_pixel, cpu_pixel)) in gpu
        .pixels()
        .chunks_exact(4)
        .zip(cpu.pixels().chunks_exact(4))
        .enumerate()
    {
        if gpu_pixel != cpu_pixel {
            diff.pixels += 1;

            if diff.first.is_none() {
                let x = (index as u32) % width;
                let y = (index as u32) / width;
                diff.first = Some((
                    x,
                    y,
                    Rgba::from_rgba([gpu_pixel[0], gpu_pixel[1], gpu_pixel[2], gpu_pixel[3]]),
                    Rgba::from_rgba([cpu_pixel[0], cpu_pixel[1], cpu_pixel[2], cpu_pixel[3]]),
                ));
            }
        }
    }

    diff
}

/// Writes an RGBA buffer as a binary PPM (`P6`), dropping alpha.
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

/// `foo.ppm` → `foo.<tag>.ppm`; a path without an extension gets the tag
/// appended.
pub(crate) fn companion_path(path: &str, tag: &str) -> String {
    let path = std::path::Path::new(path);

    match (path.file_stem(), path.extension()) {
        (Some(stem), Some(extension)) => format!(
            "{}.{tag}.{}",
            path.with_file_name(stem).display(),
            extension.to_string_lossy()
        ),
        _ => format!("{}.{tag}", path.display()),
    }
}
