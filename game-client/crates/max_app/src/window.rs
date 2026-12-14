//! The window presentation: buffers, video settings and GPU adapters.
//!
//! Split from `main` under HR-2.2; behaviour-neutral.

use super::*;

/// Reports a GPU sprite route fallback to the CPU frame on the console and in
/// the persistent `logs/maxgame.log` sink.
#[cfg(feature = "sdl")]
fn log_gpu_sprites_fallback(reason: &str) {
    let message = format!("SDL: GPU-спрайт-путь fallback (CPU): {reason}");

    eprintln!("{message}");
    tracing::warn!("{message}");
}

/// Reports the engaged GPU sprite route with its adapter and instance count on
/// the console and in the persistent `logs/maxgame.log` sink.
#[cfg(feature = "sdl")]
fn log_gpu_sprites_engaged(adapter: &str, instances: usize) {
    let message = format!(
        "SDL: GPU-спрайт-путь engaged: GPU-устройство создано на адаптере {adapter}, \
         спрайт-пасс активен, спрайт-инстансов в кадре: {instances}"
    );

    println!("{message}");
    tracing::info!("{message}");
}

/// Presentation resources of the interactive window.
///
/// One owner for the SDL window, the HD layers and the buffers they draw into,
/// so a video setting chosen in the game's `Setup` dialog
/// (`max_app::preferences`) can rebuild exactly these resources while the
/// [`App`], the running session and the screen state stay untouched
/// (presentation only).
///
/// The window shows the game frame itself — no chrome is added above it: in the
/// pixel-perfect mode the presented image is the byte-for-byte 640×480 frame
/// `Screen::render` produced, in HD it is the `640·S × 480·S` HD frame.
///
/// `aa` is the **output-layer** anti-aliasing mode of the window
/// (`docs/development/gpu-aa-design.md`), not a render factor: the HD
/// frame is always built at `R = S` ([`Self::hd_buffer`]), and
/// [`max_render::SdlWindow`] applies FXAA (or the Canvas fallback) on the way to
/// the screen.
#[cfg(feature = "sdl")]
pub(crate) struct WindowPresentation {
    /// SDL window; recreated on a resolution change, never on a state change.
    pub(crate) window: max_render::SdlWindow,
    /// The running render scale (`S = 1` for [`max_render::RenderScale::PixelPerfect`]).
    pub(crate) render_scale: max_render::RenderScale,
    /// Auto mode: `S` follows the window (`adaptive-scale.md`); an explicit
    /// launch switch or a `Setup` choice turns this off.
    auto_scale: bool,
    /// Requested output-layer anti-aliasing mode (`Off` at `S = 1`); kept so a
    /// temporary `S = 1` from the adaptive rule can restore it in HD.
    aa: AaMode,
    /// Requested factory-light glow (`bloom-design.md`); kept so a temporary
    /// `S = 1` from the adaptive rule can restore it in HD.
    bloom: max_render::BloomSettings,
    /// HD layers of the current scale; `None` in pixel-perfect (nothing loaded).
    hd: Option<max_app::HdPresenter>,
    /// `--gpu-sprites` opt-in: compose the map area `under → sprites → over` on
    /// the GPU instead of drawing the unit layer on the CPU frame.
    gpu_sprites: bool,
    /// Instance count logged for the engaged GPU sprite route (`None` until the
    /// first successful GPU sprite frame); a changed count logs again, so the
    /// diagnostic shows what the pass really draws.
    gpu_sprites_logged: Option<usize>,
    /// The map layers of the next GPU-sprite frame (built by `render_hd`,
    /// consumed by `present`).
    sprite_layers: Option<max_app::render::SpriteLayers>,
    /// `640·S × 480·S` game frame built for the HD presentation.
    hd_buffer: max_render::buffer::RgbaBuffer,
    /// Logical **game** frame size (640×480 in the client; `--width/--height` otherwise).
    base_size: (u32, u32),
    /// HD asset root, reused when a resolution change reloads the HD layers.
    remaster_root: PathBuf,
    /// Interface draws recorded while the 1:1 screen was rendered (non-session
    /// screens); consumed by [`Self::render_hd`].
    ui_capture: Option<max_render::hd_ui::HdUiCapture>,
    /// Vulkan adapters SDL reported (`probe_gpu_adapters`): the list the `Setup`
    /// dialog offers. `None` — not probed yet (an `aa = Off` run creates no GPU
    /// device until the dialog asks for the names); `Some(empty)` — probed, no
    /// Vulkan device.
    gpu_adapters: Option<max_render::GpuAdapters>,
    /// Requested GPU adapter (`display.gpu_adapter` / the `Setup` dialog);
    /// `None` — `Auto`, SDL's own choice.
    gpu_adapter: Option<String>,
    /// VRAM gauges of the HD presentation (Ar10/R7); `None` without
    /// `--debug-trace`. Recorded once per presented frame from the public
    /// `HdStats`/`vram_quota` API — presentation only, never simulation state.
    #[cfg(feature = "telemetry")]
    vram: Option<max_app::resource_metrics::VramMetrics>,
}

#[cfg(feature = "sdl")]
impl WindowPresentation {
    /// Opens the window at `resolution` (a standard target) or at `render_scale`
    /// (the legacy `--hd-scale` rule) and loads the HD layers of that scale.
    ///
    /// With `auto_scale` (no presentation switch named at launch) the initial
    /// `render_scale` is only a placeholder: the multiplier is re-measured from
    /// the real drawable after the window (and a possible fullscreen
    /// transition) exists, before the HD layers are resolved.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        title: &str,
        base_size: (u32, u32),
        resolution: Option<TargetResolution>,
        render_scale: max_render::RenderScale,
        aa: AaMode,
        bloom: max_render::BloomSettings,
        gpu_adapter: Option<String>,
        window_scale: Option<u32>,
        fullscreen: bool,
        auto_scale: bool,
        remaster_root: PathBuf,
        assets: Option<&max_app::Assets>,
        gpu_sprites: bool,
        gpu_sprites_upscale: max_render::gpu_sprites::SpriteUpscale,
    ) -> Result<Self> {
        let frame_size = base_size;
        let mut render_scale = render_scale;
        let mut window = match resolution {
            Some(target) => max_render::SdlWindow::new_with_resolution(
                title,
                frame_size.0,
                frame_size.1,
                target,
            ),
            None => max_render::SdlWindow::new_with_render_scale(
                title,
                frame_size.0,
                frame_size.1,
                render_scale,
                window_scale,
            ),
        }
        .map_err(|error| anyhow!("{error}"))?;

        // Ar10/R8: the frame-stats hook is registered right after the window
        // exists and only in a `--debug-trace` run; without it no timing code
        // runs in the GPU presentation. The window forwards the hook to the GPU
        // device whenever that device is created.
        #[cfg(feature = "telemetry")]
        if max_app::telemetry::is_active() {
            window.set_frame_stats_hook(max_app::resource_metrics::frame_stats_hook());
        }

        if fullscreen {
            // Presentation only: the 640×480 frame is unchanged, the geometry is
            // recomputed for the display (task 1.4.2).
            if let Err(error) = window.set_fullscreen(true) {
                eprintln!("UI: полноэкранный режим недоступен ({error}); окно остаётся оконным");
            }
        }

        if auto_scale {
            render_scale = choose_auto_scale(&mut window, render_scale);
        }

        // `S = 1` has no HD geometry to anti-alias: the mode is forced off so
        // the pixel-perfect frame stays byte-for-byte. The glow follows the same
        // rule (`bloom-design.md` §4.3).
        let aa = if render_scale.is_hd() {
            aa
        } else {
            AaMode::Off
        };
        let bloom = bloom.for_scale(render_scale);

        window.set_aa(aa);
        window.set_bloom(bloom);
        window.set_sprite_upscale(gpu_sprites_upscale);

        // GPU adapter (`display.gpu_adapter`, `gpu-aa-design.md`): the AA device
        // is a Vulkan device, and SDL 3.5 lets the application choose only the
        // adapter's power class. A requested **name** is resolved to its class
        // here, which needs the probe; `auto` and a class token do not, so an
        // `aa = Off` run creates no GPU device at all (the probe runs lazily
        // when the `Setup` dialog first needs the names).
        // `auto` (and an absent key) is not a request: it keeps SDL's default
        // class and needs no probe.
        let gpu_adapter = max_render::requested_adapter(gpu_adapter.as_deref()).map(str::to_string);
        let mut gpu_adapters = None;
        let resolution = match gpu_adapter.as_deref() {
            None => max_render::GpuAdapterResolution {
                class: max_render::GpuAdapterClass::HighPerformance,
                requested: None,
                fell_back: false,
            },
            Some(value) if max_render::GpuAdapterClass::parse(value).is_some() => {
                max_render::GpuAdapterResolution {
                    class: max_render::GpuAdapterClass::parse(value)
                        .unwrap_or(max_render::GpuAdapterClass::HighPerformance),
                    requested: Some(value.to_string()),
                    fell_back: false,
                }
            }
            Some(name) => {
                let adapters = probe_gpu_adapters(&mut window);
                let resolution = adapters.resolve(Some(name));
                gpu_adapters = Some(adapters);

                resolution
            }
        };
        window.set_gpu_adapter(resolution.class);

        if resolution.fell_back {
            eprintln!(
                "UI: GPU-адаптер {} недоступен — выбран адаптер по умолчанию ({})",
                gpu_adapter.as_deref().unwrap_or("auto"),
                gpu_adapters
                    .as_ref()
                    .and_then(|adapters| adapters.name_of(resolution.class))
                    .unwrap_or("SDL выбирает сам")
            );
        }

        match gpu_adapters.as_ref() {
            Some(adapters) => println!(
                "UI: GPU-адаптер AA-пути: {} ({}; запрошено {}; найдено: high-performance = {}, \
                 low-power = {})",
                adapters.name_of(resolution.class).unwrap_or("выбор SDL"),
                resolution.class.label(),
                gpu_adapter.as_deref().unwrap_or("auto"),
                adapters.high().unwrap_or("-"),
                adapters.low().unwrap_or("-")
            ),
            None => println!(
                "UI: GPU-адаптер AA-пути: {} (запрошено {})",
                resolution.class.label(),
                gpu_adapter.as_deref().unwrap_or("auto")
            ),
        }

        // `--gpu-sprites` is an HD presentation option; a requested route that
        // cannot run must say so instead of silently presenting the CPU frame.
        if gpu_sprites && !render_scale.is_hd() {
            log_gpu_sprites_fallback("--gpu-sprites требует HD-режим (S > 1)");
        }
        let gpu_sprites = gpu_sprites && render_scale.is_hd();

        let hd = load_hd_presenter(assets, render_scale, &remaster_root);
        log_hd_mode(render_scale, &window, &remaster_root, hd.as_ref());
        log_aa_mode(render_scale, aa);
        log_bloom_mode(render_scale, bloom);

        let mut presentation = Self {
            window,
            render_scale,
            auto_scale,
            aa,
            bloom,
            hd,
            gpu_sprites,
            gpu_sprites_logged: None,
            sprite_layers: None,
            hd_buffer: max_render::buffer::RgbaBuffer::new(1, 1),
            base_size,
            remaster_root,
            ui_capture: None,
            gpu_adapters,
            gpu_adapter,
            #[cfg(feature = "telemetry")]
            vram: max_app::telemetry::is_active().then(max_app::resource_metrics::VramMetrics::new),
        };

        presentation.resize_buffers();

        Ok(presentation)
    }

    /// Whether the HD presentation is active (`S > 1`).
    pub(crate) fn is_hd(&self) -> bool {
        self.render_scale.is_hd()
    }

    /// (Re)allocates the HD frame buffer for the current `S`.
    ///
    /// A resolution change lands here; it reopens neither the OS window nor the
    /// GPU device (the latter only when the window is recreated). The buffer is
    /// at `S`: anti-aliasing does not change it.
    pub(crate) fn resize_buffers(&mut self) {
        let scale = self.render_scale.scale();

        self.sprite_layers = None;
        self.hd_buffer =
            max_render::buffer::RgbaBuffer::new(self.base_size.0 * scale, self.base_size.1 * scale);
    }

    /// The video setting the window currently runs (rendered into the `Setup`
    /// dialog rows).
    ///
    /// The target is the one the window was opened at, or — after a legacy
    /// `--scale`/`--hd-scale` launch or a manual resize — the standard target of
    /// the current point size (else of the running `S`). The dialog therefore
    /// always shows a real standard target; a choice applies it fully.
    pub(crate) fn video_choice(&self) -> max_app::settings::VideoChoice {
        let target = match self.window.resolution() {
            Some(target) if target.size() == self.window.size() => Some(target),
            _ => TargetResolution::from_size(self.window.size().0, self.window.size().1)
                .or_else(|| self.window.resolution())
                .or_else(|| Some(TargetResolution::for_render_scale(self.render_scale))),
        }
        .unwrap_or(TargetResolution::R640x480);

        let mut choice = max_app::settings::VideoChoice::new_target(target, self.window.aa());
        // The glow is part of the video rows (`Glow*`), so the dialog shows the
        // one the window really runs (off at `S = 1` by construction).
        choice.bloom = self.window.bloom();

        choice
    }

    /// Requests the factory-light glow of the presentation
    /// (`Setup → Glow*`, `display.bloom`), without reopening the window.
    ///
    /// Presentation only: the [`App`]/session/screen state, the frame bytes and
    /// the snapshot/CRC are untouched — the glow is an output-layer pass of
    /// [`max_render::SdlWindow`], so it only changes what the window shows. At
    /// `S = 1` the effect is forced off (`bloom-design.md` §4.3): the
    /// pixel-perfect frame and its golden stay byte-for-byte.
    pub(crate) fn set_bloom(&mut self, requested: max_render::BloomSettings) {
        if !self.is_hd() {
            if requested.is_on() {
                println!(
                    "UI: свечение недоступно при разрешении 1:1 (S=1) — остаётся off \
                     (golden 1:1 байт-в-байт)"
                );
            }

            self.bloom = max_render::BloomSettings::off();
            self.window.set_bloom(self.bloom);

            return;
        }

        self.bloom = requested;
        self.window.set_bloom(requested);
        log_bloom_mode(self.render_scale, self.window.bloom());
    }

    /// Switches the anti-aliasing mode without reopening the window
    /// (`Setup → Antialiasing`).
    ///
    /// Presentation only: the [`App`]/session/screen state is untouched and no
    /// buffer is reallocated — `aa` is applied by the output layer, so the frame
    /// is the same bytes whatever the mode is. In pixel-perfect the mode is
    /// forced to [`AaMode::Off`] — `S = 1` has no HD frame to smooth.
    pub(crate) fn set_aa(&mut self, requested: AaMode) {
        if !self.is_hd() {
            if !requested.is_off() {
                println!("UI: сглаживание доступно только в HD-режиме (S > 1) — остаётся off");
            }

            self.aa = AaMode::Off;
            self.window.set_aa(AaMode::Off);

            return;
        }

        self.aa = requested;
        self.window.set_aa(requested);
        log_aa_mode(self.render_scale, self.window.aa());
    }

    /// The Vulkan adapters the `Setup` dialog offers, by name.
    ///
    /// Probes on the first call (two short device creations) and caches the
    /// result on the window and here: an `aa = Off` run never creates a GPU
    /// device before the dialog asks for the list.
    pub fn gpu_adapter_names(&mut self) -> Vec<String> {
        self.ensure_gpu_adapters().names()
    }

    /// Whether the adapter probe already ran (`Some`, possibly empty).
    pub fn gpu_adapters_known(&self) -> bool {
        self.gpu_adapters.is_some()
    }

    /// The probe result, running the probe on the first call.
    pub(crate) fn ensure_gpu_adapters(&mut self) -> &max_render::GpuAdapters {
        if self.gpu_adapters.is_none() {
            self.gpu_adapters = Some(probe_gpu_adapters(&mut self.window));
        }

        self.gpu_adapters
            .as_ref()
            .expect("the probe was just filled in")
    }

    /// The requested GPU adapter: a reported name, a class token, or `None` for
    /// `Auto` (SDL's default).
    pub fn gpu_adapter(&self) -> Option<String> {
        self.gpu_adapter.clone()
    }

    /// The name of the adapter the AA device really runs on, if a GPU device was
    /// created already (`None` while `aa = Off` or before the first GPU frame).
    pub fn gpu_adapter_name(&self) -> Option<String> {
        self.window.gpu_adapter_name().map(str::to_string)
    }

    /// Applies a GPU adapter choice and persists it in `settings.jsonc`
    /// (`Setup → GPU adapter`, `display.gpu_adapter`).
    ///
    /// Presentation only: the running frame, the session and the simulation are
    /// untouched. The device of the AA path is dropped now
    /// ([`max_render::SdlWindow::set_gpu_adapter`]) and recreated on the chosen
    /// adapter by the next frame. An unknown adapter falls back to SDL's default
    /// with a visible log line; the requested value is still written to the file,
    /// so a machine that temporarily lacks the adapter keeps the setting.
    pub(crate) fn apply_gpu_adapter(
        &mut self,
        requested: Option<String>,
        settings_path: Option<&std::path::Path>,
    ) -> Result<(), String> {
        let adapters = self.ensure_gpu_adapters().clone();
        let resolution = adapters.resolve(requested.as_deref());

        if resolution.fell_back {
            eprintln!(
                "UI: GPU-адаптер {} недоступен — выбран адаптер по умолчанию ({})",
                requested.as_deref().unwrap_or("auto"),
                adapters
                    .name_of(resolution.class)
                    .unwrap_or("SDL выбирает сам")
            );
        }

        self.window.set_gpu_adapter(resolution.class);
        self.gpu_adapter = requested.clone();

        if let Some(path) = settings_path {
            if let Err(error) = max_app::save_gpu_adapter(path, requested.as_deref()) {
                eprintln!(
                    "UI: не удалось сохранить display.gpu_adapter в {}: {error}",
                    path.display()
                );
            }
        }

        println!(
            "UI: GPU-адаптер {} — устройство AA будет создано на {} (S={})",
            requested.as_deref().unwrap_or("auto"),
            adapters
                .name_of(resolution.class)
                .unwrap_or("адаптере по умолчанию SDL"),
            self.render_scale.scale()
        );

        Ok(())
    }

    /// Re-evaluates the adaptive `S` after a resize or a fullscreen transition
    /// and switches the presentation **in place** when it differs.
    ///
    /// Presentation only (`adaptive-scale.md`): the OS window, the session and
    /// the screen state are untouched; the HD layers of the new scale are
    /// reloaded (the same path as [`Self::apply_video`]) and the
    /// `640·S × 480·S` frame buffer is reallocated. A no-op in explicit mode,
    /// while the rule keeps the current multiplier, and while the drawable is
    /// not measurable (see below).
    pub(crate) fn sync_auto_scale(&mut self, assets: Option<&max_app::Assets>) -> bool {
        if !self.auto_scale {
            return false;
        }

        let (output_w, output_h) = self.window.output_size();

        // A minimized/occluded window can report a zero drawable for a moment.
        // That is not a resize: measuring it would pick `S = 1` and reload the
        // HD layers, and the restore would reload them back — a visible stall
        // without any user resize. Keep the running multiplier instead.
        if output_w == 0 || output_h == 0 {
            return false;
        }

        let chosen = max_render::adaptive_scale_for_window(output_w, output_h);

        if chosen == self.render_scale {
            return false;
        }

        let previous = self.render_scale;
        self.window.set_render_scale(chosen);
        self.render_scale = chosen;
        // `S = 1` has no HD geometry to smooth; the requested mode comes back
        // with the HD frame. The glow follows the same rule (`bloom-design.md`
        // §4.3) — its requested strength and radius survive the detour.
        self.window
            .set_aa(if chosen.is_hd() { self.aa } else { AaMode::Off });
        self.window.set_bloom(self.bloom.for_scale(chosen));
        self.hd = load_hd_presenter(assets, chosen, &self.remaster_root);
        self.ui_capture = None;
        self.resize_buffers();

        let content = self.window.geometry().content_rect();

        println!(
            "UI: адаптивный масштаб {} -> {} на лету (окно {}x{} пикселей, кадр {}x{}, \
             контент {}x{})",
            previous.label(),
            chosen.label(),
            output_w,
            output_h,
            chosen.render_size().0,
            chosen.render_size().1,
            content.width,
            content.height
        );
        log_hd_mode(chosen, &self.window, &self.remaster_root, self.hd.as_ref());
        log_aa_mode(chosen, self.window.aa());
        log_bloom_mode(chosen, self.window.bloom());

        true
    }

    /// Starts recording the `MAX.RES` interface pictures of a 1:1 screen render
    /// (`S > 1` only; pixel-perfect records nothing).
    pub(crate) fn begin_ui_capture(&mut self) {
        self.ui_capture = None;

        let Some(hd) = self.hd.as_ref() else {
            return;
        };

        if let Some(registry) = hd.ui_registry() {
            max_render::hd_ui::capture_begin(registry);
        }
    }

    /// Ends the interface capture of a 1:1 screen render.
    pub(crate) fn end_ui_capture(&mut self) {
        self.ui_capture = max_render::hd_ui::capture_end();
    }

    /// Builds the HD frame of `screen` into [`Self::hd_buffer`] (no-op in the
    /// pixel-perfect mode).
    ///
    /// A match frame is rendered natively at `640·S × 480·S`
    /// ([`max_app::ui::render_session_hd`]); every other screen — the menu, a
    /// dialog, the "connecting" frame — is the nearest `×S` upscale of its 1:1
    /// picture, the per-asset fallback of `remaster-hd.md` §R5.
    ///
    /// The frame does not depend on the anti-aliasing mode: that is the output
    /// layer's job (`gpu-aa-design.md`).
    pub(crate) fn render_hd<D: Dispatcher>(
        &mut self,
        screen: &Screen,
        view: ScreenView<'_, D>,
        frame: &max_render::buffer::RgbaBuffer,
    ) where
        App<D>: SessionLocal,
    {
        let factor = self.render_scale.scale();
        self.sprite_layers = None;
        let Some(presenter) = self.hd.as_mut() else {
            return;
        };

        if matches!(screen, Screen::InSession { .. }) && view.app.is_some() {
            max_app::ui::render_session_hd(&mut self.hd_buffer, view, presenter);
        } else {
            // Every menu/dialog is a native 640×480 screen; in widescreen the
            // nearest ×S upscale is centered in the wider HD buffer.
            let upscaled =
                max_render::upscale_nearest(frame, frame.width() * factor, frame.height() * factor);

            widescreen_ui::blit_centered(&mut self.hd_buffer, &upscaled);
        }

        // Non-session screens: replace the upscaled palette interface pictures of
        // the recorded 1:1 layer with their HD textures (per-asset fallback).
        if let Some(capture) = self.ui_capture.take() {
            // The capture coordinates are the native 640×480 layer's: a wide HD
            // frame (centered menu) keeps the nearest upscale, the per-asset
            // substitution applies only when the buffer is the native frame.
            if self.hd_buffer.width() == frame.width() * factor
                && self.hd_buffer.height() == frame.height() * factor
            {
                if let Some(hd) = self.hd.as_mut() {
                    hd.apply_ui_capture(&mut self.hd_buffer, frame, &capture, factor);
                }
            }
        }

        // The opt-in GPU sprite pass (`--gpu-sprites`): build the map layers of
        // this frame and upload their textures. A failure keeps the CPU frame
        // (`present` falls back) and switches the flag off for this run.
        if self.gpu_sprites
            && self.render_scale.is_hd()
            && self.window.should_present()
            && matches!(screen, Screen::InSession { .. })
        {
            if let Some(app) = view.app {
                if app.chrome_active() && app.local_notice().is_none() {
                    if let Some(assets) = app.assets() {
                        let layers = self.hd.as_mut().and_then(|hd| app.sprite_layers_hd(hd));

                        if let Some(layers) = layers {
                            if let Some(source) = self
                                .hd
                                .as_ref()
                                .map(|hd| max_app::hd::HdSpriteSource::new(hd, assets))
                            {
                                match self
                                    .window
                                    .preload_sprite_textures(&layers.sprites, &source)
                                {
                                    Ok(()) => self.sprite_layers = Some(layers),
                                    Err(error) => {
                                        log_gpu_sprites_fallback(&format!(
                                            "недоступен ({error}) — кадр выводится CPU-путём"
                                        ));
                                        self.gpu_sprites = false;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// Presents the game frame.
    ///
    /// The frame (`frame`, 640×480 at `S = 1`, `640·S × 480·S` in HD) is handed
    /// to the window **unchanged**: there is no window chrome and no composition,
    /// so the presented bytes are the bytes the game drew. The anti-aliasing
    /// (`Setup → Antialiasing`) belongs to [`max_render::SdlWindow`] and is
    /// applied to exactly these bytes: `aa = Off` stays the historical upload.
    pub(crate) fn present(
        &mut self,
        frame: &max_render::buffer::RgbaBuffer,
        bloom_regions: max_render::BloomRegions,
    ) -> Result<()> {
        // The zone covers the whole output step: the HD/1:1 frame choice plus the
        // upload/GPU pass in `max_render::SdlWindow::present` (Canvas upload or
        // the FXAA pass + blit). Presentation only — never part of the simulation.
        tracy_zone!("present");

        // Which glow classes may seed this frame (`bloom-design.md` §2.6): the
        // map classes are off while a UI overlay covers the map, the fuel class
        // is on only in its dialogs.
        self.window.set_bloom_regions(bloom_regions);

        // The HD frame is built in `hd_buffer`; in pixel-perfect it is `frame`.
        let game_frame = match self.hd.as_ref() {
            Some(_) => &self.hd_buffer,
            None => frame,
        };

        // The opt-in GPU sprite composite (D7): the layers were built and their
        // textures preloaded by `render_hd`. On a failure the CPU frame is
        // presented instead and the flag is switched off for this run.
        if let Some(layers) = self.sprite_layers.take() {
            match self.window.present_sprites(
                game_frame,
                &layers.under,
                &layers.over,
                &layers.sprites,
                layers.map_rect,
            ) {
                Ok(()) => {
                    // Engaged diagnostic: the frame really went through the GPU
                    // sprite pass. Log once and again only when the instance
                    // count changes, so a steady scene does not flood the log.
                    let instances = layers.sprites.len();
                    if self.gpu_sprites_logged != Some(instances) {
                        self.gpu_sprites_logged = Some(instances);
                        log_gpu_sprites_engaged(
                            self.window
                                .gpu_adapter_name()
                                .unwrap_or("адаптер по умолчанию SDL"),
                            instances,
                        );
                    }

                    if let Some(hd) = self.hd.as_mut() {
                        hd.set_gpu_sprite_bytes(self.window.gpu_sprite_bytes());
                    }

                    #[cfg(feature = "telemetry")]
                    if let Some(vram) = self.vram.as_ref() {
                        let used = self.hd.as_ref().map(|hd| hd.stats().total_bytes() as u64);

                        vram.record(used, max_app::vram_quota(self.render_scale) as u64);
                    }

                    return Ok(());
                }
                Err(error) => {
                    log_gpu_sprites_fallback(&format!(
                        "недоступен ({error}) — кадр выводится CPU-путём"
                    ));
                    self.gpu_sprites = false;
                }
            }
        }

        let presented = self
            .window
            .present(game_frame)
            .map_err(|error| anyhow!("{error}"));

        if presented.is_ok() {
            if let Some(hd) = self.hd.as_mut() {
                hd.set_gpu_sprite_bytes(self.window.gpu_sprite_bytes());
            }
        }

        // Ar10/R7: the two VRAM gauges after each presented frame. `hd` is the
        // public `HdPresenter`; a pixel-perfect run has none, so no `used`
        // value is recorded (the series is honestly absent) and the budget is 0.
        #[cfg(feature = "telemetry")]
        if presented.is_ok() {
            if let Some(vram) = self.vram.as_ref() {
                let used = self.hd.as_ref().map(|hd| hd.stats().total_bytes() as u64);

                vram.record(used, max_app::vram_quota(self.render_scale) as u64);
            }
        }

        presented
    }

    /// Rebuilds the window and the render target for a `Setup` video choice.
    ///
    /// A dialog choice is explicit, so it also stops the adaptive rule
    /// (`adaptive-scale.md`) for the rest of the run: the selected target and
    /// its `S` are what the window presents until the next launch.
    ///
    /// Presentation only: the logical 640×480 coordinates, the [`App`] state,
    /// the session and the screen machine are untouched. The standard target
    /// [`VideoChoice::resolution`] fixes the point size of the window and its
    /// render scale; the HD layers are reloaded for the new `S`, the
    /// anti-aliasing mode is dropped when the new scale is `S = 1` and the frame
    /// buffers are resized. A failure leaves the current window in place.
    ///
    /// The OS window is swapped through
    /// [`max_render::SdlWindow::reopen_with_resolution`] and **not** through the
    /// constructor: SDL3 allows only one `EventPump` alive at a time, so building
    /// a second `SdlWindow` next to the running one fails with "an `EventPump`
    /// instance is already alive" and leaves the old mode on screen.
    pub(crate) fn apply_video(
        &mut self,
        video: max_app::settings::VideoChoice,
        assets: Option<&max_app::Assets>,
    ) -> Result<()> {
        let target = video.resolution;
        let scale = target.render_scale();

        // A `Setup` choice is explicit: it fixes the target and its `S` and
        // stops the adaptive rule for the rest of the run (`adaptive-scale.md`).
        self.auto_scale = false;

        // The window already presents this target (same point size, same `S`):
        // only the anti-aliasing mode may differ, and the caller sets it.
        if self.window.size() == target.size() && self.render_scale == scale {
            return Ok(());
        }

        self.window
            .reopen_with_resolution(target)
            .map_err(|error| anyhow!("{error}"))?;

        self.render_scale = scale;
        // `S = 1` has no HD geometry to smooth and no HD frame to glow: the
        // pixel-perfect frame stays byte-for-byte, so both are dropped with the
        // HD layers (`bloom-design.md` §4.3).
        if !scale.is_hd() {
            self.window.set_aa(AaMode::Off);
            self.window.set_bloom(max_render::BloomSettings::off());
        }
        self.hd = load_hd_presenter(assets, scale, &self.remaster_root);
        self.ui_capture = None;
        self.resize_buffers();

        let (width, height) = self.base_size;
        let (window_width, window_height) = self.window.size();

        println!(
            "UI: разрешение переключено на {} (S={}) — кадр {width}x{height}, \
             окно {window_width}x{window_height} точек",
            target.label(),
            scale.label()
        );
        log_hd_mode(scale, &self.window, &self.remaster_root, self.hd.as_ref());
        log_aa_mode(scale, self.window.aa());
        log_bloom_mode(scale, self.window.bloom());

        Ok(())
    }
}
