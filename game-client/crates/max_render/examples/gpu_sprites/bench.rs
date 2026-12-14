//! The GPU-vs-CPU performance bench (P7) and the presentation soak.

use super::*;

use std::time::Instant;

/// Warm-up frames of a bench cell.
const WARMUP: u32 = 10;

/// Runs the P7 bench: CPU sprite draw against the GPU sprite pass at the same
/// scale, 100+ units by default.
pub(crate) fn run_bench(
    options: &Options,
    scene: &Scene,
) -> Result<(), Box<dyn std::error::Error>> {
    let Some(mut window) = gate::open_window(scene, options.adapter, true)? else {
        return Ok(());
    };
    let frame = RgbaBuffer::filled(scene.width, scene.height, Rgba::BLACK);
    let mut cpu_frame = RgbaBuffer::new(scene.width, scene.height);

    for _ in 0..WARMUP {
        scene.render_cpu(&mut cpu_frame);
        gate::present_scene(&mut window, scene, &frame)?;
    }

    let mut cpu_samples = Vec::with_capacity(options.samples as usize);
    let mut gpu_samples = Vec::with_capacity(options.samples as usize);

    for sample in 0..options.samples {
        let mut measure_cpu = || {
            let started = Instant::now();
            scene.render_cpu(&mut cpu_frame);
            started.elapsed().as_secs_f64() * 1000.0
        };
        let mut measure_gpu = || {
            let started = Instant::now();
            gate::present_scene(&mut window, scene, &frame)
                .expect("the warmed GPU sprite frame must present");
            started.elapsed().as_secs_f64() * 1000.0
        };

        if sample.is_multiple_of(2) {
            cpu_samples.push(measure_cpu());
            gpu_samples.push(measure_gpu());
        } else {
            gpu_samples.push(measure_gpu());
            cpu_samples.push(measure_cpu());
        }
    }

    let cpu_mean = mean(&cpu_samples);
    let cpu_median = median(cpu_samples.clone());
    let gpu_mean = mean(&gpu_samples);
    let gpu_median = median(gpu_samples.clone());
    let ratio = if cpu_median > 0.0 {
        gpu_median / cpu_median
    } else {
        0.0
    };
    let fps = |ms: f64| if ms > 0.0 { 1000.0 / ms } else { 0.0 };
    let budget = 1000.0 / 60.0;

    println!(
        "GPU-SPRITES P7 bench: scale={} zoom={} units={} samples={} draws={} upscale={}",
        scene.scale.label(),
        scene.zoom,
        scene.units.len(),
        options.samples,
        scene.sprites.len(),
        options.upscale.label(),
    );
    println!(
        "GPU-SPRITES P7 mode=cpu median_ms={cpu_median:.3} mean_ms={cpu_mean:.3} \
         fps={:.1} budget60={:.1}%",
        fps(cpu_median),
        cpu_median / budget * 100.0,
    );
    println!(
        "GPU-SPRITES P7 mode=gpu median_ms={gpu_median:.3} mean_ms={gpu_mean:.3} \
         fps={:.1} budget60={:.1}% cache_bytes={}",
        fps(gpu_median),
        gpu_median / budget * 100.0,
        window.gpu_sprite_bytes(),
    );
    println!(
        "GPU-SPRITES P7 gpu_vs_cpu ratio={ratio:.3} verdict={}",
        if ratio <= 1.0 { "ok" } else { "SLOWER" }
    );

    if ratio > 1.0 {
        return Err(
            format!("P7 bench failed: the GPU frame is {ratio:.3}× the CPU draw time").into(),
        );
    }

    Ok(())
}

/// Presents `frames` frames of the scene and reports the rate and the resident
/// GPU sprite cache bytes. Used for the `--gpu-sprites` soak evidence.
pub(crate) fn run_soak(
    options: &Options,
    scene: &Scene,
    frames: u32,
) -> Result<(), Box<dyn std::error::Error>> {
    let Some(mut window) = gate::open_window(scene, options.adapter, false)? else {
        return Ok(());
    };
    let frame = RgbaBuffer::filled(scene.width, scene.height, Rgba::BLACK);
    let cache_after_preload = window.gpu_sprite_bytes();
    let started = Instant::now();

    for _ in 0..frames {
        gate::present_scene(&mut window, scene, &frame)?;
    }

    let elapsed = started.elapsed().as_secs_f64();
    let cache_after = window.gpu_sprite_bytes();
    println!(
        "GPU-SPRITES P7 soak: frames={frames} upscale={} wall_s={elapsed:.3} fps={:.1} \
         cache_bytes_after_preload={cache_after_preload} cache_bytes_after={cache_after} \
         cache_stable={}",
        options.upscale.label(),
        if elapsed > 0.0 {
            frames as f64 / elapsed
        } else {
            0.0
        },
        cache_after == cache_after_preload,
    );

    if cache_after != cache_after_preload {
        return Err("soak failed: the resident GPU sprite cache grew".into());
    }

    Ok(())
}

fn mean(samples: &[f64]) -> f64 {
    if samples.is_empty() {
        0.0
    } else {
        samples.iter().sum::<f64>() / samples.len() as f64
    }
}

fn median(mut samples: Vec<f64>) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }

    samples.sort_by(f64::total_cmp);
    let mid = samples.len() / 2;

    if samples.len().is_multiple_of(2) {
        (samples[mid - 1] + samples[mid]) / 2.0
    } else {
        samples[mid]
    }
}
