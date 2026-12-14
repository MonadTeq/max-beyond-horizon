//! HD presentation setup: GPU adapters, scaling and frame logging.
//!
//! Split from `main` under HR-2.2; behaviour-neutral.

use super::*;

#[cfg(feature = "sdl")]
pub(crate) fn build_ui_runtime() -> Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("tokio runtime (UI)")
}

/// Reports a GPU sprite route fallback to the CPU frame on the console and in
/// the persistent `logs/maxgame.log` sink.
#[cfg(feature = "sdl")]
pub(crate) fn log_gpu_sprites_fallback(reason: &str) {
    let message = format!("SDL: GPU-спрайт-путь fallback (CPU): {reason}");

    eprintln!("{message}");
    tracing::warn!("{message}");
}

/// Reports the engaged GPU sprite route with its adapter and instance count on
/// the console and in the persistent `logs/maxgame.log` sink.
#[cfg(feature = "sdl")]
pub(crate) fn log_gpu_sprites_engaged(adapter: &str, instances: usize) {
    let message = format!(
        "SDL: GPU-спрайт-путь engaged: GPU-устройство создано на адаптере {adapter}, \
         спрайт-пасс активен, спрайт-инстансов в кадре: {instances}"
    );

    println!("{message}");
    tracing::info!("{message}");
}

/// Which glow classes may seed the frame of `screen` (`bloom-design.md` §2.6).
///
/// The map classes (factory lights and flashes) are only trusted while the map
/// is visible without a UI overlay: modal dialogs, the unit command popup, the
/// reports window, the chat line and the panel info overlays all draw text or
/// icons over the map (the measured yellow `(255,255,0)` unit labels/circles are
/// the pale-yellow flash `+3`), so they turn the map classes off. The fuel bars
/// are only visible in the allocation, X-FER and cargo dialogs, so the fuel class
/// is on only there. Any other screen shows no target of the effect.
#[cfg(feature = "sdl")]
pub(crate) fn bloom_regions_for<D: Dispatcher>(
    screen: &Screen,
    app: &App<D>,
) -> max_render::BloomRegions {
    use max_render::BloomRegions;

    match screen {
        Screen::InSession { .. } => bloom_regions_for_session(app),
        Screen::PreGame(flow) => match flow.stage {
            max_app::pregame::PreGameStage::Mobilize(_) => BloomRegions::for_frame(false, true),
            _ => BloomRegions::none(),
        },
        _ => BloomRegions::none(),
    }
}

/// The classes of a plain session frame: the map unless a UI overlay is over it,
/// otherwise a fuel-bar dialog, otherwise nothing.
#[cfg(feature = "sdl")]
pub(crate) fn bloom_regions_for_session<D: Dispatcher>(app: &App<D>) -> max_render::BloomRegions {
    use max_render::BloomRegions;

    if app.alloc_menu().is_some() || app.transfer_menu().is_some() {
        return BloomRegions::for_frame(false, true);
    }

    let hud = app.hud();

    if app.unit_menu().is_some()
        || app.reports().is_some()
        || hud.chat.is_active()
        || panel_map_overlay(hud.panels)
    {
        return BloomRegions::none();
    }

    BloomRegions::for_frame(true, false)
}

/// The info toggles that draw text/icons over the map (`Panels`).
#[cfg(feature = "sdl")]
pub(crate) fn panel_map_overlay(panels: max_app::PanelState) -> bool {
    panels.survey
        || panels.status
        || panels.colors
        || panels.hits
        || panels.ammo
        || panels.range
        || panels.scan
        || panels.grid
        || panels.names
        || panels.lock
}

/// HD layers of `scale`; `None` in pixel-perfect (nothing is loaded then).
#[cfg(feature = "sdl")]
pub(crate) fn load_hd_presenter(
    assets: Option<&max_app::Assets>,
    scale: max_render::RenderScale,
    root: &std::path::Path,
) -> Option<max_app::HdPresenter> {
    if !scale.is_hd() {
        return None;
    }

    Some(match assets {
        Some(assets) => max_app::HdPresenter::load(assets, scale, root),
        None => max_app::HdPresenter::empty(scale),
    })
}

/// Adaptive `S` of the window's current drawable, applied in place.
///
/// The rule (`adaptive-scale.md`) measures the 4:3 content area of the drawable
/// and picks the largest multiplier that covers it 1:1 or as a downscale. The
/// OS window is kept exactly as it is (size, position, fullscreen state); only
/// the frame layout changes. Returns the multiplier the window now runs.
#[cfg(feature = "sdl")]
pub(crate) fn choose_auto_scale(
    window: &mut max_render::SdlWindow,
    current: max_render::RenderScale,
) -> max_render::RenderScale {
    let (output_w, output_h) = window.output_size();
    let chosen = max_render::adaptive_scale_for_window(output_w, output_h);

    if chosen == current {
        return current;
    }

    window.set_render_scale(chosen);

    let content = window.geometry().content_rect();

    println!(
        "UI: адаптивный масштаб {} -> {} (окно {}x{} пикселей, кадр {}x{}, контент {}x{})",
        current.label(),
        chosen.label(),
        output_w,
        output_h,
        chosen.render_size().0,
        chosen.render_size().1,
        content.width,
        content.height
    );

    chosen
}

/// One line with the resolved HD layer counts and VRAM (diagnostics).
#[cfg(feature = "sdl")]
pub(crate) fn log_hd_mode(
    scale: max_render::RenderScale,
    window: &max_render::SdlWindow,
    root: &std::path::Path,
    presenter: Option<&max_app::HdPresenter>,
) {
    let Some(presenter) = presenter else {
        return;
    };
    let stats = presenter.stats();

    println!(
        "UI: HD-режим {} (кадр {}x{}, окно {}x{} точек), remaster={} — \
         тайлы={} спрайты={} тени={} хром={} шрифты={}, VRAM {:.1} MiB",
        scale.label(),
        scale.render_size().0,
        scale.render_size().1,
        window.size().0,
        window.size().1,
        root.display(),
        stats.hd_tiles,
        stats.hd_sprites,
        stats.hd_shadows,
        stats.hd_chrome,
        stats.hd_fonts,
        stats.total_mib()
    );
}

/// One line with the resolved anti-aliasing mode of the output layer
/// (diagnostics, `gpu-aa-design.md`).
#[cfg(feature = "sdl")]
pub(crate) fn log_aa_mode(scale: max_render::RenderScale, aa: AaMode) {
    if !scale.is_hd() {
        return;
    }

    let (width, height) = scale.render_size();

    match aa {
        AaMode::Off => println!(
            "UI: сглаживание off — кадр {width}x{height} выводится через Canvas (1:1 по пикселям)"
        ),
        AaMode::Fxaa => println!(
            "UI: сглаживание fxaa — один проход FXAA на кадре {width}x{height}, затем blit в окно (GPU, Vulkan/SPIR-V)"
        ),
        AaMode::Smaa => println!(
            "UI: сглаживание smaa — три прохода SMAA (края → веса → смешивание) на кадре \
             {width}x{height}, затем blit в окно (GPU, Vulkan/SPIR-V)"
        ),
    }
}

/// One line with the resolved factory-light glow of the output layer
/// (diagnostics, `bloom-design.md`).
#[cfg(feature = "sdl")]
pub(crate) fn log_bloom_mode(scale: max_render::RenderScale, bloom: max_render::BloomSettings) {
    if !scale.is_hd() {
        return;
    }

    let (width, height) = scale.render_size();

    if bloom.is_on() {
        println!(
            "UI: свечение on — маски {w}x{h} (¼ кадра {width}x{height}), база {} лог. px/{}% и \
             {} тапов, вспышка {} лог. px/{}% и {} тапов, топливо {}% (GPU, Vulkan/SPIR-V; \
             bloom-design.md)",
            bloom.radius,
            bloom.intensity_percent,
            bloom.taps(scale.scale()),
            bloom.flash_radius,
            bloom.flash_intensity_percent,
            bloom.flash_taps(scale.scale()),
            bloom.fuel_intensity_percent,
            w = width / max_render::BLOOM_DOWNSCALE,
            h = height / max_render::BLOOM_DOWNSCALE,
        );
    } else {
        println!(
            "UI: свечение off — кадр {width}x{height} без пост-прохода блума \
             (гейт байт-в-байт)"
        );
    }
}

/// Probes the Vulkan adapters of the presentation device (`gpu-aa-design.md`).
///
/// One device creation per power class; a machine without a working Vulkan device
/// yields an empty list (the `Setup` dialog then offers `Auto` only) and one log
/// line — the launch itself never fails on it.
#[cfg(feature = "sdl")]
pub(crate) fn probe_gpu_adapters(window: &mut max_render::SdlWindow) -> max_render::GpuAdapters {
    match window.probe_gpu_adapters() {
        Ok(adapters) => adapters,
        Err(error) => {
            eprintln!(
                "UI: список GPU-адаптеров недоступен ({error}) — используется адаптер по умолчанию \
                 SDL"
            );

            max_render::GpuAdapters::default()
        }
    }
}
