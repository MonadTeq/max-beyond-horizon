//! The present/toggle loop of the gate: the interactive probe and the PPM dump.
//!
//! Split from `gpu_aa` under HR-2.2; behaviour-neutral.

use super::*;

use max_render::bloom::{
    BloomSettings, BLOOM_INTENSITY_CHOICES, BLOOM_RADIUS_CHOICES, BLOOM_RADIUS_MAX,
    BLOOM_RADIUS_MIN, DEFAULT_BLOOM_RADIUS,
};
use max_render::render_scale::AaMode;
use max_render::sdl_window::{SdlWindow, WindowInput, WindowKey};

pub(crate) fn run(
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
pub(crate) fn run_dump(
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
