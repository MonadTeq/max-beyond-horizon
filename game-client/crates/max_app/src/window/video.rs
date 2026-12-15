//! The video switches of the window presentation: the `Setup` resolution,
//! filter, anti-aliasing and glow, and the layout they rebuild.
//!
//! Split from `window` under HR-2.2; behaviour-neutral.

use super::*;

impl WindowPresentation {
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
        // The glow is set by `display.bloom`/the CLI, not by a dialog row; the
        // choice still carries the one the window really runs (off at `S = 1`
        // by construction).
        choice.bloom = self.window.bloom();
        // The `Filter` row shows the filter the window really runs.
        choice.filter = self.window.presentation_filter();

        choice
    }

    /// The resolved widescreen switch of the launch.
    pub(crate) fn widescreen(&self) -> WidescreenSetting {
        self.widescreen
    }

    /// Re-resolves the wide logical frame from the launch switch and the named
    /// window target and installs it on `app`.
    ///
    /// Presentation only: the frame is part of the running presentation, not of
    /// the match. A Setup resolution change, a fullscreen transition and a
    /// session start can all rebuild the window or replace the application; the
    /// same rule is re-applied after them, so the wide map never falls back to
    /// the native 640×480 frame while the window runs a selected target. A
    /// legacy custom `--width/--height` frame with widescreen off is left alone.
    pub(crate) fn sync_widescreen<D: Dispatcher>(&self, app: &mut App<D>) {
        let target = self.window.resolution();
        let setting = self.widescreen();

        if setting == WidescreenSetting::Off && target.is_none() {
            return;
        }

        app.apply_widescreen_layout(setting, target);
    }

    /// Switches the filter of the final swapchain blit without reopening the
    /// window (`Setup → Filter`).
    ///
    /// Presentation only: the render frame, the simulation and the snapshot/CRC
    /// are untouched; the golden 1:1 frame is unchanged.
    pub(crate) fn set_filter(&mut self, filter: max_render::render_scale::PresentationFilter) {
        if self.window.presentation_filter() == filter {
            return;
        }

        self.window.set_presentation_filter(filter);
        println!("UI: фильтр презентации {}", filter.label());
    }

    /// Requests the factory-light glow of the presentation
    /// (`display.bloom`/the CLI), without reopening the window.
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
    /// (`display.aa`/`--aa`; the `Setup` dialog no longer edits it).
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
    /// [`max_render::SdlWindow::reopen_with_resolution_frame`] and **not**
    /// through the constructor: SDL3 allows only one `EventPump` alive at a
    /// time, so building a second `SdlWindow` next to the running one fails with
    /// "an `EventPump` instance is already alive" and leaves the old mode on
    /// screen.
    ///
    /// The logical content frame is re-resolved from the launch widescreen
    /// switch and the new target: the wide frame follows the selected target
    /// (a 4:3 launch does not keep a narrow frame after a 16:9 choice), and a
    /// resolution change never silently drops widescreen. The caller mirrors the
    /// same layout on the application.
    ///
    /// The lower-level reopen already skips an identical presentation, so this
    /// method is only called for a real target change (the filter/AA/glow
    /// changes on the same target must not rebuild the window while fullscreen).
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

        let frame = self.widescreen.layout_for(Some(target)).frame_size();
        self.window
            .reopen_with_resolution_frame(target, frame)
            .map_err(|error| anyhow!("{error}"))?;

        self.render_scale = scale;
        self.base_size = frame;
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
