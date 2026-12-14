//! Command-line modes and the presentation switches.
//!
//! Split from `main` under HR-2.2; behaviour-neutral. The argument parser lives
//! in `parse_cli` (also split under HR-2.2).

use super::*;

/// What to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Demo,
    NewGame,
    Connect,
    /// P2P host: ENet server + server-side lobby (`PLAN-host-mode.md` §5 H2)
    /// and the host's own lockstep match (H3).
    Host,
    Ui,
}

impl Cli {
    /// The presentation mode and render scale of `--hd` / `--hd-scale`
    /// (`remaster-hd.md` §R7), **flags only**: an empty flag set normalizes to
    /// `S = 1`. The launch default is the same 1:1 through
    /// [`Self::presentation_settings`] and `settings::DEFAULT_RENDER_SCALE`; HD
    /// is an explicit presentation choice, and the pixel-perfect `640×480`
    /// pipeline never loads a remaster asset.
    ///
    /// This is the CLI-only normalization used by the tests of the flags;
    /// [`Self::presentation_settings`] adds the `settings.jsonc` layer.
    #[cfg(test)]
    pub(crate) fn presentation(
        &self,
    ) -> Result<(max_render::PresentationMode, max_render::RenderScale)> {
        max_render::PresentationMode::from_flags(self.hd, self.hd_scale)
            .map_err(|error| anyhow!("{error}"))
    }

    /// The effective presentation: `CLI > settings.jsonc > default`
    /// (`max_app::settings`). The CLI flags are the same parameters
    /// [`Self::presentation`] normalizes; the file supplies the values the
    /// command line did not name.
    #[cfg_attr(not(feature = "sdl"), allow(dead_code))]
    pub(crate) fn presentation_settings(
        &self,
        settings: &max_app::settings::Settings,
    ) -> Result<max_app::settings::PresentationSettings> {
        max_app::settings::resolve(
            max_app::settings::CliPresentation {
                hd: self.hd,
                hd_scale: self.hd_scale,
                resolution: self.resolution,
                aa: self.aa,
                bloom: self.bloom,
                bloom_intensity: self.bloom_intensity,
                bloom_radius: self.bloom_radius,
                bloom_flash_intensity: self.bloom_flash_intensity,
                bloom_flash_radius: self.bloom_flash_radius,
                bloom_fuel_intensity: self.bloom_fuel_intensity,
                window_scale: self.window_scale,
                fullscreen: self.fullscreen,
                filter: self.filter,
                widescreen: self.widescreen,
            },
            settings,
        )
        .map_err(|error| anyhow!("{error}"))
    }

    pub(crate) fn parse() -> Result<Self> {
        let cli = Self::parse_from(std::env::args().skip(1))?;
        cli.ensure_gui_available()?;
        Ok(cli)
    }

    /// Starts the Tracy client when this run asked for a profile: `--tracy` or
    /// `MAXBRH_TRACY=1` (`docs/development/profiling.md`).
    ///
    /// Called once from [`main`], before the first frame, so the zones of the
    /// startup and of the first frame are already recorded. A build without the
    /// `profile-tracy` feature links no profiler: the request is reported and the
    /// run continues unchanged (the flag is not an error).
    pub(crate) fn start_tracy(&self) {
        if !self.tracy && !tracy_env_enabled() {
            return;
        }

        if max_core::tracy::start() {
            println!(
                "TRACY: клиент запущен — подключите Tracy.exe для записи зон \
                 (localhost; on-demand: сбор начинается с подключением сервера)"
            );
        } else {
            println!(
                "TRACY: сборка без feature profile-tracy — профилирование недоступно \
                 (соберите: cargo build -p max_app --features profile-tracy)"
            );
        }
    }

    /// The telemetry request of this run (Ar9): `None` without `--debug-trace`.
    ///
    /// [`max_app::telemetry::init`] receives this config; `None` means the run
    /// installs only the file `fmt` subscriber and starts no OTLP exporter.
    pub(crate) fn trace_exporter(&self) -> Option<max_app::telemetry::TelemetryConfig> {
        if !self.debug_trace {
            return None;
        }

        Some(max_app::telemetry::TelemetryConfig::otlp(
            self.metrics_endpoint,
            log_level(),
        ))
    }

    /// GUI (default mode, also `--ui`) requires the `sdl` feature — it is in
    /// default (`sdl-from-source`), so we get here only with a build using
    /// `--no-default-features`. Headless modes (`--demo`/`--new-game`/
    /// `--connect` without `--sdl`) do not require SDL.
    #[cfg(not(feature = "sdl"))]
    pub(crate) fn ensure_gui_available(&self) -> Result<()> {
        if self.mode == Mode::Ui {
            bail!(
                "GUI-режим (запуск без флагов или --ui) требует сборки с feature sdl \
                 (в default-features), а этот бинарь собран с --no-default-features: \
                 cargo run -p max_app (без --no-default-features)\n\
                 headless-режимы: --demo <save>, --new-game, --host, \
                 --connect <host> --join <game>"
            );
        }
        Ok(())
    }

    #[cfg(feature = "sdl")]
    pub(crate) fn ensure_gui_available(&self) -> Result<()> {
        Ok(())
    }

    pub(crate) fn new_game_config(&self) -> NewGameConfig {
        let mut config = NewGameConfig::p2_reference();

        config.planet = self.config.planet;
        if let Some(seed) = self.seed {
            config.seed = seed;
        }
        if let Some(raw) = self.raw {
            config.raw = ResourceLevel::new(raw).expect("level validated by CLI");
        }
        if let Some(fuel) = self.fuel {
            config.fuel = ResourceLevel::new(fuel).expect("level validated by CLI");
        }
        if let Some(gold) = self.gold {
            config.gold = ResourceLevel::new(gold).expect("level validated by CLI");
        }
        if let Some(derelicts) = self.derelicts {
            config.derelicts = ResourceLevel::new(derelicts).expect("level validated by CLI");
        }
        config.player_team = max_core::team::TeamId(self.config.team_slot);
        config.human_teams = vec![config.player_team];
        config.clans[self.config.team_slot as usize] = self.config.clan;

        config
    }
}
