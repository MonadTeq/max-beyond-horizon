//! Application state: configuration, the universe, ticks and digests.
//!
//! Split from `lib` under HR-2.2; behaviour-neutral.

use super::*;

impl<D: Dispatcher> App<D> {
    /// Configuration.
    pub fn config(&self) -> &AppConfig {
        &self.config
    }
    /// Editable configuration (e.g. before `init_assets`).
    pub fn config_mut(&mut self) -> &mut AppConfig {
        &mut self.config
    }
    /// Assigns the `llm` section of `settings.jsonc` for the next local match
    /// (`ai-plugin-design.md` §6.3, N11).
    pub fn set_slot_providers(&mut self, providers: Option<max_ai_llm::SlotProviders>) {
        self.slot_providers = providers;
    }
    /// The configured LLM document (`None` — no LLM model is configured).
    pub fn slot_providers(&self) -> Option<&max_ai_llm::SlotProviders> {
        self.slot_providers.as_ref()
    }
    /// Assigns the training-tree settings (`drivers.bt_tree` of `settings.jsonc`,
    /// cycle 6) for the next local match.
    ///
    /// Without an explicit strategy (`BtTreeSettings::explicit == false`) the tree
    /// derives its profile from the clan of the slot it leads
    /// ([`settings::BtTreeSettings::profile_for_clan`],
    /// `analysis/glow-clan-landing.md` §2).
    pub fn set_bt_tree_settings(&mut self, settings: settings::BtTreeSettings) {
        self.bt_tree = settings;
    }
    /// Assigns an **explicit** training-tree strategy (the named strategy wins the
    /// clan, as in the oracle).
    pub fn set_bt_tree_profile(&mut self, profile: max_drivers::StrategyProfile) {
        self.bt_tree = settings::BtTreeSettings::with_profile(profile);
    }
    /// The configured training-tree settings (no explicit strategy by default).
    pub const fn bt_tree_settings(&self) -> settings::BtTreeSettings {
        self.bt_tree
    }
    /// Adapter diagnostics of the driver that leads `team` (tokens, prompt, commands).
    ///
    /// The smoke run (`examples/llm_smoke.rs`) uses it to log a live provider match;
    /// the simulation never reads it.
    pub fn driver_report(&self, team: TeamId) -> Option<max_drivers::DriverReport> {
        self.driver_host.report(team)
    }
    /// Assembles the application around a world built by `make_universe` (stage C §4.2).
    ///
    /// The single constructor body of both surfaces: [`App::new`] passes an empty
    /// `LocalDispatcher` world, [`App::new_network`] a `NetworkDispatcher` one.
    /// Everything around the universe is dispatcher-agnostic. The world arrives from
    /// a closure so that the large `GameUniverse` is built once, in place, instead
    /// of being copied through a by-value argument (the state is ~75 KB and debug
    /// builds memcpy it on every move).
    pub(crate) fn with_universe(
        config: AppConfig,
        make_universe: impl FnOnce() -> GameUniverse<D>,
    ) -> Self {
        let viewport = Viewport::new(config.screen_width, config.screen_height);
        let universe = make_universe();
        let universe_events = universe.subscribe();
        let turn_events = universe.subscribe();
        let music_events = universe.subscribe();

        Self {
            config,
            universe,
            universe_events,
            turn_events,
            music_events,
            assets: None,
            viewport,
            ticks: 0,
            applied_commands: 0,
            hud: hud::HudState::new(),
            local: None,
            net_turn_timer: None,
            match_team_names: std::array::from_fn(|_| String::new()),
            driver_host: max_drivers::DriverHost::new(),
            slot_providers: None,
            bt_tree: settings::BtTreeSettings::default(),
            build_menu: None,
            build_site: None,
            save_load: None,
            last_save_slot: saveload::DEFAULT_SAVE_SLOT,
            save_confirm: None,
            exit_dialog: None,
            exit_was_paused: false,
            upgrade_menu: None,
            research_menu: None,
            unit_menu: None,
            unit_stats: None,
            reports: None,
            repair_shop: None,
            self_destruct: None,
            sounds: Vec::new(),
            unit_sounds: Vec::new(),
            unit_sfx: unitsfx::SelectedUnitSounds::default(),
            unit_loop: None,
            unit_loop_restart: false,
            pause_dialog: None,
            pause_was_paused: false,
            alloc_menu: None,
            transfer_menu: None,
            help: None,
            help_mode: None,
            visual_units: std::collections::HashMap::new(),
            visual_goals: std::collections::HashMap::new(),
            visual_paths: std::collections::HashMap::new(),
            visual_speeds: std::collections::HashMap::new(),
            corpse_visuals: std::collections::BTreeMap::new(),
            effect_offsets: std::collections::HashMap::new(),
            effect_parents: std::collections::HashMap::new(),
            closing_visual_team: None,
            vision: vision::VisionView::default(),
            frame_anims: std::collections::HashMap::new(),
            hover_anims: std::collections::HashMap::new(),
            water_bob_anims: std::collections::HashMap::new(),
            color_cycles: max_render::palette::ColorCycles::new(),
            palette_clock: anim::PaletteClockPolicy::Frame,
            match_result: None,
            palette_turn: None,
            cycle_palette: None,
            growth_anims: std::collections::HashMap::new(),
            portrait: None,
            portrait_playing: false,
            panel_anim: panel_anim::PanelAnimation::new(),
            landing_anim: landing_anim::LandingAnimation::new(),
            preferences: Preferences::default(),
            campaign_mission_count: None,
            campaign_mission_index: None,
            preferences_dialog: None,
            build_marker_step: 0,
            build_marker_elapsed: 0.0,
            marker_color_index: 0xFF,
            marker_color_elapsed: 0.0,
            scroll: scroll::ScrollState::new(),
            zoom_anchor: None,
        }
    }
    /// Narrow install API (SDL/UI Stage C3): adopts a world built or loaded elsewhere.
    ///
    /// This is the **install channel** of the application, the counterpart of the
    /// command channel: install code (a new match, a V70 load, the network lobby)
    /// writes the simulation here, UI code never calls it. `App.universe` is
    /// `pub(crate)`, so outside the crate this method and [`App::install_world`]
    /// are the only entries that put a world into the application; inside the crate
    /// this is the only assignment site of the field.
    ///
    /// The adoption is atomic for the application state around the world (shared by
    /// the local generator, the load and the network `initialize_game`): the facade
    /// event cursors are re-subscribed (the buffer of a fresh world starts empty),
    /// the tick/command counters and all per-match UI state start over, and the
    /// camera is focused on the player's team. `enemy_halt` is a live
    /// `Preferences` setting of the simulation, not a save field
    /// (`saveload.cpp:1175` writes only the timers), so it is applied here for
    /// every install path.
    /// Narrow install API (SDL/UI Stage C3): accepts an already-built world.
    ///
    /// The single point that assigns the facade field (outside constructors), and the
    /// single point that resets per-match application state. The install-tail config
    /// (e.g. `set_player_team(ALIEN)` for hot-seat) runs **after** this call: the order
    /// `adopt_universe(focus_player) → install-tail(set_player_team)` is FIXED and
    /// covered by the golden hot-seat frames — do not merge the tail into this method
    /// (it would reorder `focus` before the team switch and break golden).
    pub fn adopt_universe(&mut self, universe: GameUniverse<D>) {
        self.universe = universe;
        self.universe.set_enemy_halt(self.preferences.enemy_halt);
        // `GameManager_InitGame` reads the debug settings when a match starts
        // (`game_manager.cpp:3024-3027`: `real_time`; `disable_fire` is read live by
        // C++, so its persisted value applies from the first step as well). Team
        // control slots are not copied here: they are the setup screen's
        // (`LocalSetup::team_types`), which already built this world.
        self.universe
            .set_disable_fire(self.preferences.disable_fire);
        self.universe.set_real_time(self.preferences.real_time);
        // `fast_movement` ("Double Unit Steps"): the turn-close drain walks the
        // closing routes twice as fast (C++ `GameManager_FastMovement`,
        // `game_manager.cpp:3027`), so the simulation keeps the drawing tempo.
        self.universe
            .set_fast_movement(self.preferences.fast_movement);
        self.universe_events = self.universe.subscribe();
        self.turn_events = self.universe.subscribe();
        self.music_events = self.universe.subscribe();
        self.ticks = 0;
        self.applied_commands = 0;
        self.hud.clear();
        self.local = None;
        // The campaign position belongs to the match that is being replaced: the
        // mission start / V70 load records the new one right after this install
        // (`campaign::`). The mission count of the registry stays known.
        self.campaign_mission_index = None;
        self.build_menu = None;
        self.save_load = None;
        // `GameManager_InitGame` (`game_manager.cpp:3053`): a new match targets the
        // autosave slot for the quick save until a slot is written or loaded.
        self.last_save_slot = saveload::DEFAULT_SAVE_SLOT;
        self.save_confirm = None;
        self.upgrade_menu = None;
        self.research_menu = None;
        self.unit_menu = None;
        self.self_destruct = None;
        self.alloc_menu = None;
        self.transfer_menu = None;
        self.help = None;
        self.help_mode = None;
        self.zoom_anchor = None;
        // The result screen belongs to the match that produced it.
        self.match_result = None;
        self.reset_visual_state();
        self.focus_player();
        // Starting snapshot of the visual positions (see `load_game`).
        self.update_visual_units(0.0);
    }
    /// Narrow install API (SDL/UI Stage C3): builds a new match world and installs it.
    ///
    /// The single world-building entry of the application: it creates the facade for
    /// the match dispatcher, runs the shared generator (`build_world_into`) and
    /// adopts the result through [`App::adopt_universe`]. Both install paths — the
    /// local `new_game_on_surface` and the network `initialize_game` — differ only in
    /// the dispatcher they pass, so the canonical world bytes are identical
    /// (`game-universe-stage-c.md` §4.1).
    ///
    /// The world is built into a local facade and moved into the application once
    /// (the state is ~75 KB): installation happens once per match, while the tick
    /// path never moves it.
    pub fn install_world(
        &mut self,
        config: &NewGameConfig,
        surface: &SurfaceMap,
        dispatcher: D,
    ) -> NewGameReport {
        let mut universe = GameUniverse::with_dispatcher(dispatcher);
        let report = build_world_into(config, surface, &mut universe);
        self.adopt_universe(universe);
        report
    }
    /// Test access to the facade (integration tests and examples only; Stage C3).
    ///
    /// `App.universe` is `pub(crate)` since Stage C3: production code outside the
    /// crate uses the command channel ([`App::submit`]/[`App::tick`]), the install
    /// API ([`App::install_world`]/[`App::adopt_universe`]) or the read-only
    /// [`App::state_ref`]. Integration tests compile as separate crates and cannot
    /// use `#[cfg(test)]` items, so this hidden accessor keeps the raw fixture
    /// access they need (unit placement, team setup, direct `apply_now`). It is
    /// **not** part of the stable API and must not be used by production code.
    #[doc(hidden)]
    pub fn universe_mut(&mut self) -> &mut GameUniverse<D> {
        &mut self.universe
    }
    /// Loads the game data for `planet` and returns its surface map.
    ///
    /// The `.WRL` map is part of the game data, not of the match state: a match on
    /// another planet re-reads [`AppConfig`] (the former body of `new_game`).
    pub(crate) fn ensure_surface(&mut self, planet: Planet) -> Result<SurfaceMap> {
        self.config.planet = planet;

        if self.assets.as_ref().map(|assets| assets.planet) != Some(planet) {
            self.init_assets()?;
        }

        Ok(self
            .assets
            .as_ref()
            .expect("assets loaded above")
            .world
            .surface_map())
    }
    /// Installs the planet of a V70 save — `ResourceManager_InitInGameAssets(world_index)`
    /// (`saveload.cpp:796`, `resource_manager.cpp:1147,1183-1185`).
    ///
    /// The map of a V70 file is **data**: the surface and cargo bytes are read
    /// from the save itself (`saveload.cpp:825-829`). The terrain tiles
    /// (`gfx.cpp:175`), the minimap and the music of the match come from the
    /// planet `World` (`SNOW_1 + world_index`, `resource_manager.cpp:1183-1185`),
    /// which the oracle rebuilds on load and records in `settings["world"]`.
    /// The port keeps that planet in [`AppConfig`]: a headless run without
    /// assets only remembers it for a later [`App::init_assets`], while an
    /// application with loaded assets re-reads them for the save's planet.
    ///
    /// Without this step a loaded match keeps the planet of the menu/`--world`
    /// assets: `SAVE1.CAM` (`world = 16`, Islandia / `GREEN_5`) was drawn with
    /// the `SNOW_1` tiles of the default configuration.
    pub(crate) fn install_save_planet(&mut self, planet: Planet) -> Result<()> {
        let reload = match self.assets.as_ref() {
            // Headless run: nothing to re-read, the planet is kept for `init_assets`.
            None => false,
            Some(assets) => assets.planet != planet,
        };
        let previous = self.config.planet;
        self.config.planet = planet;

        if !reload {
            return Ok(());
        }

        match self.init_assets() {
            Ok(_) => Ok(()),
            Err(error) => {
                self.config.planet = previous;
                Err(error.context(format!("V70 load: no planet assets for {planet:?}")))
            }
        }
    }
    /// Carries the user settings of the lobby application into the network one
    /// (stage C §4.2).
    ///
    /// The interactive client may already have loaded `settings.json` (`--ui`) on
    /// the `App<LocalDispatcher>` that ran the lobby; the match must keep them —
    /// `enemy_halt` is simulation state, not only a UI preference.
    pub(crate) fn adopt_user_settings(&mut self, other: &App<LocalDispatcher>) {
        self.preferences = other.preferences.clone();
    }
    /// The facade view of the match state (pull model, stage A).
    ///
    /// This is the renderer-facing read path: a borrowed snapshot without a clone.
    /// The name is `state_ref`, not `snapshot`, because [`App::snapshot`] already
    /// returns the canonical state bytes and the stage-A task keeps it as is.
    pub fn state_ref(&self) -> StateRef<'_> {
        self.universe.snapshot()
    }
    /// Takes the outgoing transport DTOs (`drain_outgoing`, stage B §6b).
    ///
    /// `submit(Broadcast)` accumulates `NetworkCommand::Command` in the facade; the
    /// network driver is the only owner of the transport, so it drains them after
    /// [`App::tick`] and broadcasts them through the session.
    pub fn drain_outgoing(&mut self) -> Vec<max_core::universe::NetworkCommand> {
        self.universe.drain_outgoing()
    }
    /// Submits a command through the facade (the single point of change).
    ///
    /// This is the lockstep entry: the facade routes it (`Local`/`Broadcast`/
    /// `Drop`), queues it and plans the outgoing DTOs. The immediate barrier/FSM
    /// packets do not come here (stage C §5; decisions A5/A6).
    pub fn submit(&mut self, command: Command) -> SubmitOutcome {
        self.universe.submit(command)
    }
    /// Applies a command immediately and counts it (the FSM/immediate channel).
    ///
    /// Stage C §5 removed the public `App::apply` bridge: the lockstep path is
    /// [`App::submit`]. The HUD order flush, the build menus and the network
    /// pacing packet (`01`) still need the effect before the next tick, so they
    /// call the facade FSM channel [`GameUniverse::apply_now`] here, and the
    /// diagnostic counter [`App::applied_commands`] keeps counting only the
    /// commands that the application applies itself.
    ///
    /// SDL/UI Stage B (B3): this is not a second command API — the argument is
    /// always a `Command` from the channel (the same one `submit` would queue), and
    /// `tests/channel_equivalence.rs` proves the byte equivalence with
    /// `submit` + `tick` for every UI command kind. A command that is *not*
    /// equivalent (a barrier consent, `06`) must not be routed here.
    pub(crate) fn apply_immediate(&mut self, command: Command) -> ApplyOutcome {
        let outcome = self.universe.apply_now(command);

        if outcome == ApplyOutcome::Applied {
            self.applied_commands += 1;
        }

        outcome
    }
    /// How many ticks have run since loading/generation.
    pub fn ticks(&self) -> u64 {
        self.ticks
    }
    /// How many commands were applied successfully.
    pub fn applied_commands(&self) -> u64 {
        self.applied_commands
    }
    /// Loads game data from the [`AppConfig`] paths.
    ///
    /// Returns a report; a repeated call re-reads the files.
    pub fn init_assets(&mut self) -> Result<AssetsReport> {
        let assets = Assets::load(&self.config)?;
        let report = assets.report();

        for warning in &report.warnings {
            tracing::warn!("assets: {warning}");
        }
        tracing::info!(
            "assets: MAX.RES={} PATCHES.RES={} world={} ({}) {}x{} sprites={}",
            report.max_res_entries,
            report.patches_res_entries,
            report.world,
            report.world_source,
            report.world_size.0,
            report.world_size.1,
            report.sprite_count()
        );

        self.assets = Some(assets);

        // `WINDOW_MAIN_MAP` (180,18) 448×448: with the 1:1 chrome the map is drawn
        // into that window of the 640×480 frame, so the camera view is the map
        // window, not the whole frame (`WindowManager_MapWidth/MapHeight`,
        // `window_manager.cpp:202-230`). Clamping against the 640×480 frame kept the
        // camera at least 96 px away from the map's left/top edge, so the first cell
        // (`001-001`) was never visible in the map window.
        if self.chrome_active() {
            let area = max_render::layout::MAIN_MAP;
            self.viewport
                .set_view_size(area.width as u32, area.height as u32);
        } else {
            self.viewport
                .set_view_size(self.config.screen_width, self.config.screen_height);
        }

        Ok(report)
    }
    /// One simulation tick (`GameManager_ProcessTick`) — the single application
    /// clock of the network loop **and** of the local match.
    ///
    /// SDL/UI Stage B (B3): the local loop (`local.rs::local_update`) calls this
    /// method instead of repeating the sequence (`selected_order_snapshot` →
    /// `universe.tick` → `collect_facade_sounds` → `auto_select_after_tick` →
    /// `ticks += 1`) inline. The order of the steps is the former inline one, so
    /// the local frame stays byte-identical.
    ///
    /// It also repeats the UI hook `UnitInfo::MoveFinished` → `AutoSelectNext`
    /// (`auto_select`) for the network loop: selection is local UI state,
    /// so the setting works in a lockstep match too.
    pub fn tick(&mut self) -> TickReport {
        tracy_zone!("App::tick");

        let before = self.selected_order_snapshot();
        // Stage A: the tick goes through the facade (the single time-advance point).
        self.universe.tick();
        // Combat sounds of this tick (`UnitInfo::PrepareFire`/`StartExplosion`):
        // the facade moved them from the state into the event stream.
        self.collect_facade_sounds();
        // The engine/building/turret sounds of the selected unit
        // (`UnitInfo::Move`, `UnitsManager_ProcessOrderBuild`, `ORDER_STATE_ATTACK_BEGINNING`).
        self.collect_selected_unit_sounds();
        self.auto_select_after_tick(before);
        self.ticks += 1;

        TickReport {
            tick: self.ticks,
            turn_counter: self.state_ref().turn_counter(),
            game_state: self.state_ref().game_state(),
            units: self.state_ref().unit_count(),
        }
    }
    /// Canonical state digest.
    pub fn digest(&self) -> AppDigest {
        AppDigest::capture(self.state_ref(), self.ticks)
    }
    /// Canonical state bytes ([`GameState::snapshot_bytes`]).
    ///
    /// The same snapshot whose CRC is part of [`AppDigest::state_digest`];
    /// convenient to save to a file and compare two runs byte by byte.
    pub fn snapshot(&self) -> Vec<u8> {
        self.state_ref().snapshot_bytes()
    }
    /// Centers the camera on the first significant unit of the local player.
    ///
    /// This is `GameManager_GetFirstRelevantUnit` (`game_manager.cpp:3140`), not
    /// "the first unit in the list": C++ looks for a **mine** (`Access_GetFirstMiningStation`),
    /// then the first active ground/sea, air and, finally,
    /// stationary unit. Earlier the camera stood on the first unit of the canonical
    /// traversal — which is `GROUND_COVER` (`SMLSLAB`/`LRGSLAB`), one cell
    /// down-left of the base. Because of the shift, clicks computed from the base hit
    /// the neighboring cell with the stationary mine: it was selected, the move
    /// order answered «Unit cannot move (air/stationary)», and the unit did not move.
    pub fn focus_player(&mut self) {
        self.focus_team(self.state_ref().player_team());
    }
    /// The same camera anchor for `team` — the hot-seat first-turn view of a human
    /// whose `camera_position` is not known yet (`GameManager_UpdatePanelButtons`
    /// restores the site-select camera, `game_manager.cpp:3750`; its place in the
    /// port is the team's base).
    pub fn focus_team(&mut self, team: TeamId) {
        let mut grid = None;

        // 1. `Access_GetFirstMiningStation`: a team mine in `StationaryUnits`.
        for id in self
            .state_ref()
            .unit_list(max_core::unit::UnitListKind::Stationary)
        {
            if let Some(unit) = self.state_ref().unit(*id) {
                if unit.team == team && unit.unit_type == UnitType::MiningStation {
                    grid = Some(unit.grid);
                    break;
                }
            }
        }

        // 2. `Access_GetFirstActiveUnit` over three lists in C++ order.
        if grid.is_none() {
            for kind in [
                max_core::unit::UnitListKind::MobileLandSea,
                max_core::unit::UnitListKind::MobileAir,
                max_core::unit::UnitListKind::Stationary,
            ] {
                for id in self.state_ref().unit_list(kind) {
                    if let Some(unit) = self.state_ref().unit(*id) {
                        if unit.team == team && unit.orders != max_core::enums::UnitOrder::Idle {
                            grid = Some(unit.grid);
                            break;
                        }
                    }
                }

                if grid.is_some() {
                    break;
                }
            }
        }

        if let Some(grid) = grid {
            self.viewport.center_on_grid(grid.x, grid.y);
        }
    }
}
