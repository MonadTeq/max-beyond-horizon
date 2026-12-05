//! The performance bench of the output paths: the AA table and the glow table.
//!
//! Split from `gpu_aa` under HR-2.2; behaviour-neutral.

use super::*;

use std::time::Instant;

use max_render::bloom::{
    BloomSettings, BLOOM_RADIUS_MAX, DEFAULT_BLOOM_INTENSITY, DEFAULT_BLOOM_RADIUS,
};
use max_render::render_scale::AaMode;
use max_render::sdl_window::SdlWindow;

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

pub(crate) fn run_bench() -> Result<(), Box<dyn std::error::Error>> {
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
