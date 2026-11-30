//! Manual gate of the GPU anti-aliasing passes and the AA performance bench
//! (`max-brh-docs/development/gpu-aa-design.md`, `profiling.md`).
//!
//! `nextest` runs headless and without a device, so the shader passes themselves
//! cannot be part of the automated suite: this example is the **synthetic test**
//! of the gate. It draws hard-edged geometry at the render resolution of `S = 2`
//! (1-pixel stripes, a 45° line, a circle, flat colour blocks), presents it
//! through [`max_render::SdlWindow`] and toggles the mode with `F`:
//!
//! * `off` — the frame is uploaded by the Canvas path, every edge is a hard
//!   black/white step and every flat block keeps its exact colour;
//! * `fxaa` — one GPU pass: the edges get intermediate grey levels, the flat
//!   blocks and the 1-pixel stripe pattern stay as they are;
//! * `smaa` — three GPU passes (edge detection, blending weights, neighborhood
//!   blending) with the reference `AreaTex`/`SearchTex` LUTs.
//!
//! Exit codes: `0` when every requested frame was presented (the whole GPU path
//! ran), `1` when the device, the shaders or the swapchain could not be used.
//!
//! # Performance bench
//!
//! `--bench` measures the AA cost of the three output paths at `S = 2` and
//! `S = 4`: the GPU reference (upload + blit, no AA pass), FXAA (one pass) and
//! SMAA (three passes). Every frame is submitted with a fence and the CPU waits
//! for it, and the swapchain runs with `PresentMode::Immediate`, so the measured
//! frame time is the real GPU + submit cost, not the display refresh. The AA
//! pass cost of a mode is its frame time minus the reference frame time; the
//! numbers are fixed in `max-brh-docs/development/profiling.md`.
//!
//! ```sh
//! cargo run -p max_render --features sdl-from-source --example gpu_aa -- --frames 90
//! cargo run -p max_render --features sdl-from-source --example gpu_aa -- --aa smaa
//! cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- --bench
//! # the same frame through the historical Canvas path, for the visual diff:
//! cargo run -p max_render --features sdl-from-source --example gpu_aa -- --aa off
//! # interactive: omit --frames, `F` toggles FXAA, Esc closes the window
//! ```

use std::time::Instant;

use max_render::buffer::RgbaBuffer;
use max_render::gpu_adapter::{GpuAdapterClass, GpuAdapters};
use max_render::render_scale::{AaMode, RenderScale};
use max_render::sdl_window::{SdlWindow, WindowInput, WindowKey};
use max_render::Rgba;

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
                dump = Some(
                    args.next()
                        .unwrap_or_else(|| "gpu_aa.ppm".to_string()),
                );
            }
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
                        eprintln!("gpu_aa: --adapter expects high-performance or low-power, got {value}");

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

    let result = if bench {
        run_bench()
    } else if let Some(path) = dump {
        run_dump(&path, aa, adapter, scale)
    } else {
        run(frames, aa, adapter, scale)
    };

    if let Err(error) = result {
        eprintln!("gpu_aa: {error}");

        std::process::exit(1);
    }
}

fn run(
    frames: u32,
    start: AaMode,
    adapter: GpuAdapterClass,
    scale: u32,
) -> Result<(), Box<dyn std::error::Error>> {
    let render_scale = RenderScale::from_scale(scale).ok_or("unsupported scale")?;
    let mut window = SdlWindow::new_with_render_scale(
        "M.A.X. GPU AA probe (F — AA on/off)",
        FRAME_WIDTH,
        FRAME_HEIGHT,
        render_scale,
        Some(1),
    )
    .map_err(|error| error.to_string())?;

    window.set_gpu_adapter(adapter);
    let mut aa = if render_scale.is_hd() { start } else { AaMode::Off };

    window.set_aa(aa);

    let frame = synthetic_frame(FRAME_WIDTH * scale, FRAME_HEIGHT * scale);
    let mut presented = 0u32;

    println!(
        "gpu_aa: кадр {}x{}, сглаживание {} (F — переключить, Esc — выход)",
        frame.width(),
        frame.height(),
        aa.label()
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
        "gpu_aa: OK, presented {presented} frames with {} (effective {})",
        aa.label(),
        window.aa().label()
    );

    if let Some(name) = window.gpu_adapter_name() {
        println!("gpu_aa: устройство создано на адаптере {name}");
    }

    Ok(())
}

/// Presents one synthetic frame in `aa` mode and dumps the AA target as a PPM.
///
/// The manual pixel gate: `--aa off` dumps the GPU **reference** frame (upload +
/// blit, no pass), `--aa fxaa`/`--aa smaa` the smoothed one. Comparing the files
/// shows what the pass changed: flat blocks must stay byte-identical, edges must
/// gain intermediate levels.
fn run_dump(
    path: &str,
    aa: AaMode,
    adapter: GpuAdapterClass,
    scale: u32,
) -> Result<(), Box<dyn std::error::Error>> {
    let render_scale = RenderScale::from_scale(scale).ok_or("unsupported scale")?;
    let mut window = SdlWindow::new_with_render_scale(
        "M.A.X. GPU AA probe (dump)",
        FRAME_WIDTH,
        FRAME_HEIGHT,
        render_scale,
        Some(1),
    )
    .map_err(|error| error.to_string())?;

    window.set_gpu_adapter(adapter);

    let reference = aa.is_off();
    // The reference dump also runs through the GPU device; only the pass is
    // skipped (`present_reference`).
    window.set_aa(if reference { AaMode::Fxaa } else { aa });

    let frame = synthetic_frame(FRAME_WIDTH * scale, FRAME_HEIGHT * scale);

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
        "gpu_aa: dumped {}x{} ({}) to {path}",
        dumped.width(),
        dumped.height(),
        aa.label()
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

/// Prints the probed adapter names of both classes.
fn print_adapters(adapters: &GpuAdapters, selected: GpuAdapterClass) {
    if adapters.is_empty() {
        println!("gpu_aa: адаптеры Vulkan не найдены");

        return;
    }

    for class in GpuAdapterClass::ALL {
        let name = adapters.name_of(class).unwrap_or("<нет адаптера этого класса>");
        let marker = if class == selected { " (выбран)" } else { "" };

        println!("gpu_aa: адаптер {} = {name}{marker}", class.label());
    }
}

/// The measured cell of the bench: median frame time.
#[derive(Debug, Clone, Copy, Default)]
struct Cell {
    median_ms: f64,
}

/// Measures one AA chain at one render scale, offscreen and fence-waited.
///
/// The window is only used to claim the GPU device: a presented frame is
/// throttled by the desktop compositor to the display refresh rate, which would
/// hide the pass cost. `reference` skips the pass (upload + submit only), so the
/// difference is the AA cost.
fn bench_cell(
    scale: RenderScale,
    aa: AaMode,
    reference: bool,
    adapter: GpuAdapterClass,
) -> Result<Cell, Box<dyn std::error::Error>> {
    let repeats = if reference { 1 } else { BENCH_REPEATS };

    let mut window = SdlWindow::new_with_render_scale(
        "M.A.X. GPU AA bench",
        FRAME_WIDTH,
        FRAME_HEIGHT,
        scale,
        Some(1),
    )
    .map_err(|error| error.to_string())?;

    window.set_gpu_adapter(adapter);
    // The reference cell also runs through the GPU device; only the pass is
    // skipped (`present_offscreen` with `reference = true`).
    window.set_aa(if reference { AaMode::Fxaa } else { aa });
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

    let mut sorted = times.clone();
    sorted.sort();

    let median = sorted[sorted.len() / 2].as_secs_f64();

    Ok(Cell {
        median_ms: median * 1000.0,
    })
}

fn run_bench() -> Result<(), Box<dyn std::error::Error>> {
    println!(
        "gpu_aa bench: synthetic {FRAME_WIDTH}x{FRAME_HEIGHT} frame, {BENCH_FRAMES} frames/cell, \
         {BENCH_REPEATS} AA chains per frame, offscreen + fence wait"
    );

    if let Ok(adapters) = max_render::GpuPresenter::probe_adapters() {
        print_adapters(&adapters, GpuAdapterClass::HighPerformance);
    }

    println!("| S | mode | frame ms | AA chain ms | AA % | frame fps | pass ms |");
    println!("|---|---|---|---|---|---|---|");

    for scale in [RenderScale::Hd2, RenderScale::Hd4] {
        let reference = match bench_cell(
            scale,
            AaMode::Off,
            true,
            GpuAdapterClass::HighPerformance,
        ) {
            Ok(cell) => cell,
            Err(error) => {
                println!("| {} | off | FAILED: {error} | | | | |", scale.scale());

                continue;
            }
        };

        for (label, aa) in [("fxaa", AaMode::Fxaa), ("smaa", AaMode::Smaa)] {
            match bench_cell(scale, aa, false, GpuAdapterClass::HighPerformance) {
                Ok(cell) => {
                    // One measured frame = upload + BENCH_REPEATS chains; the
                    // reference frame is the same upload without a chain.
                    let chains_ms = (cell.median_ms - reference.median_ms).max(0.0);
                    let chain_ms = chains_ms / f64::from(BENCH_REPEATS);
                    let frame_ms = reference.median_ms + chain_ms;
                    let pass_ms = chain_ms / f64::from(if aa == AaMode::Smaa {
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
                        if frame_ms > 0.0 { 1000.0 / frame_ms } else { 0.0 },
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

    frame
}
