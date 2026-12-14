//! The SDL UI loop's widescreen/filter glue (split from `ui_loop` under
//! HR-2.2).
//!
//! Presentation only: resolves the W1 logical frame of the launch and keeps
//! the session buffer on the resolved frame size. The simulation, the
//! snapshot/CRC and the golden 1:1 frame are untouched.

use super::*;
use max_render::buffer::RgbaBuffer;
use max_render::widescreen::WideLayout;

/// The resolved widescreen frame of the launch.
pub(crate) struct WideFrame {
    /// The logical layout (native 640×480 or the W1 wide frame).
    pub(crate) layout: WideLayout,
    /// Whether widescreen was enabled by the settings.
    pub(crate) enabled: bool,
    /// The logical frame presented by the window and rendered by a session.
    pub(crate) frame_size: (u32, u32),
    /// Whether [`WideFrame::apply`] must install the layout on the `App`.
    apply_layout: bool,
}

impl WideFrame {
    /// Installs the resolved layout on the application (a no-op for the legacy
    /// custom `--width/--height` frame with widescreen off).
    pub(crate) fn apply(&self, app: &mut App) {
        if self.apply_layout {
            app.set_wide_layout(self.layout);
        }
    }

    /// Launch diagnostics: the wide frame and the presentation filter.
    pub(crate) fn log(&self, filter: max_render::PresentationFilter) {
        if self.enabled {
            println!(
                "UI: широкоэкранная карта W1: кадр {}x{}, окно карты {}x{} ({}x{} тайлов, \
                 1:1 без растяжения)",
                self.frame_size.0,
                self.frame_size.1,
                self.layout.map_rect().width,
                self.layout.map_rect().height,
                self.layout.full_tiles().0,
                self.layout.full_tiles().1
            );
        }

        if filter.is_linear() {
            println!(
                "UI: фильтр презентации linear — блит кадра в swapchain сглаживается \
                 (кадр 1:1 не меняется)"
            );
        }
    }
}

/// Resolves W1 (aspect-fit) for the launch: `H = 480`, `W = ceil(480·Ww/Hw)`
/// for the window target (16:9 when only the desktop fit is known). Without
/// widescreen the native 640×480 layout applies, except for the legacy custom
/// `--width/--height` frame which keeps its own size.
pub(crate) fn resolve_layout(
    resolved: &max_app::settings::PresentationSettings,
    config: &max_app::AppConfig,
) -> WideFrame {
    let enabled = resolved.widescreen.enabled_for(resolved.resolution);
    let layout = if enabled {
        let (width, height) = resolved.resolution.map_or((16, 9), |target| target.size());

        WideLayout::for_aspect(width, height)
    } else {
        WideLayout::native()
    };

    // `--width/--height` (the legacy custom full-screen frame) keeps its own
    // logical size when widescreen is off; the 640×480 default is the native
    // layout. Widescreen explicitly replaces the frame with W1.
    let custom_frame = !enabled
        && (config.screen_width, config.screen_height)
            != (
                max_render::layout::WINDOW_WIDTH as u32,
                max_render::layout::WINDOW_HEIGHT as u32,
            );

    WideFrame {
        layout,
        enabled,
        frame_size: if custom_frame {
            (config.screen_width, config.screen_height)
        } else {
            layout.frame_size()
        },
        apply_layout: !custom_frame,
    }
}

/// Prints the `S = 1` overrides of the output-layer effects: anti-aliasing and
/// the factory-light glow are forced off in the pixel-perfect mode, and the
/// reason must be visible instead of silently ignored.
pub(crate) fn log_forced_off(
    cli: &Cli,
    settings: &max_app::settings::Settings,
    render_scale: max_render::RenderScale,
) {
    if render_scale == max_render::RenderScale::PixelPerfect
        && (cli.aa.is_some_and(|aa| aa.is_on()) || settings.display.aa.is_some_and(|aa| aa.is_on()))
    {
        println!(
            "UI: сглаживание off — при разрешении 1:1 (S=1) GPU-сглаживание принудительно отключено"
        );
    }

    if render_scale == max_render::RenderScale::PixelPerfect
        && (cli.bloom == Some(true) || settings.display.bloom == Some(true))
    {
        println!(
            "UI: свечение off — при разрешении 1:1 (S=1) свечение огней заводов принудительно \
             отключено (golden 1:1 байт-в-байт)"
        );
    }
}

/// Copies an upscaled native screen into the HD buffer: the same frame when the
/// sizes match, otherwise centered on black (widescreen menus keep their 4:3
/// layout in the middle of the wide frame, with no stretch).
pub(crate) fn blit_centered(dst: &mut RgbaBuffer, src: &RgbaBuffer) {
    if (dst.width(), dst.height()) == (src.width(), src.height()) {
        dst.pixels_mut().copy_from_slice(src.pixels());

        return;
    }

    dst.fill(max_render::buffer::Rgba::BLACK);
    let offset_x = (dst.width() - src.width()) / 2;
    let offset_y = (dst.height() - src.height()) / 2;
    let source_stride = src.stride();
    let target_stride = dst.stride();
    let row_bytes = src.width() as usize * max_render::BYTES_PER_PIXEL;

    for row in 0..src.height() as usize {
        let source = row * source_stride;
        let target = (offset_y as usize + row) * target_stride
            + offset_x as usize * max_render::BYTES_PER_PIXEL;
        dst.pixels_mut()[target..target + row_bytes]
            .copy_from_slice(&src.pixels()[source..source + row_bytes]);
    }
}

/// Keeps the session buffer on the resolved logical frame: the wide session
/// frame in widescreen, the native 640×480 screen for every menu/dialog.
pub(crate) fn fit_buffer(buffer: &mut RgbaBuffer, screen: &Screen, app: &App, config: &AppConfig) {
    let target_size = if matches!(screen, Screen::InSession { .. }) {
        app.viewport().screen()
    } else {
        (config.screen_width, config.screen_height)
    };

    if (buffer.width(), buffer.height()) != target_size {
        *buffer = RgbaBuffer::new(target_size.0, target_size.1);
    }
}
