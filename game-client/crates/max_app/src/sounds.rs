//! Presentation audio: effects, music events and unit loops.
//!
//! Split from `lib` under HR-2.2; behaviour-neutral.

use super::*;

use crate::hud::NoticeKind;

impl<D: Dispatcher> App<D> {
    /// Whether a map cell is inside the current map view — `GameManager_IsInsideMapView`
    /// (`game_manager.cpp`, the gate of the off-screen event voices).
    pub(crate) fn unit_inside_map_view(&self, grid: Point) -> bool {
        self.map_viewport().visible_tiles().is_some_and(|range| {
            grid.x >= range.x0 && grid.x <= range.x1 && grid.y >= range.y0 && grid.y <= range.y1
        })
    }
    /// Puts a sound into the frame queue (played by `main.rs` via `AudioPlayer`).
    pub fn play_sfx(&mut self, sfx: sfx::Sfx) {
        self.sounds.push(sfx);
    }
    /// Sounds accumulated since the previous call.
    pub fn take_sounds(&mut self) -> Vec<sfx::Sfx> {
        std::mem::take(&mut self.sounds)
    }
    /// Current sound queue (for tests/QA).
    pub fn sounds(&self) -> &[sfx::Sfx] {
        &self.sounds
    }
    /// Takes combat events from the simulation and turns them into frame sounds.
    ///
    /// Called right after `GameState::tick` (in [`App::tick`] and
    /// `App::local_update`): the simulation accumulates `max_core::UnitSound`
    /// (`PrepareFire`/`StartExplosion`), while the resource and volume are chosen by the
    /// `SC_UNITS` table ([`sfx::combat_sound`]). The queue is played once per frame by
    /// [`App::present_combat_audio`] (`main.rs`), which is what keeps a shot's sound
    /// in the frame of its flash; a mock player is used in tests.
    pub fn collect_combat_sounds(&mut self) -> usize {
        // The frame queue: `main.rs` takes it every frame. QA/headless runs
        // do not play sound, so old events are trimmed so that the queue
        // does not grow over tens of thousands of soak frames.
        const MAX_QUEUED: usize = 64;

        let events = self.universe.take_unit_sounds();
        let camera = sfx::CameraAttenuation::for_viewport(&self.map_viewport());
        let mut added = 0;

        for event in events {
            if let Some(sound) = sfx::combat_sound(event) {
                // `PlaySfx` multiplies the table volume by the positional factors
                // (`sound_manager.cpp:483-484`) at the event's cell (`:465-466`).
                self.unit_sounds.push(camera.apply(sound, event.grid));
                added += 1;
            }
        }

        if self.unit_sounds.len() > MAX_QUEUED {
            let excess = self.unit_sounds.len() - MAX_QUEUED;
            self.unit_sounds.drain(0..excess);
        }

        added
    }
    /// Takes the combat sounds of the facade event stream ([`App::tick`], stage A).
    ///
    /// The facade publishes `GameEvent::Sound` from `GameState::unit_sounds`, so the
    /// frame queue stays exactly the same as with [`App::collect_combat_sounds`].
    ///
    /// It also consumes [`GameEvent::EnemySpotted`] — the radar ping of
    /// `UnitInfo::SpotByTeam` (`unitinfo.cpp:2833-2834`): the `MESSAGE_BOX_NOTICE`
    /// «Enemy %s in radar range.» (`GameManager_NotifyEvent`,
    /// `game_manager.cpp:3458`) and the log line. The other events are ignored in
    /// stage A: the local match still reads its UI reports from the state
    /// (`local.rs`, the `local_update` tick path).
    pub(crate) fn collect_facade_sounds(&mut self) -> usize {
        const MAX_QUEUED: usize = 64;

        // Separate field borrows: the cursor and the facade are disjoint fields.
        let events = self.universe_events.drain(&mut self.universe);
        let camera = sfx::CameraAttenuation::for_viewport(&self.map_viewport());
        let mut added = 0;

        for event in events {
            match event {
                GameEvent::Sound(event) => {
                    if let Some(sound) = sfx::combat_sound(event) {
                        self.unit_sounds.push(camera.apply(sound, event.grid));
                        added += 1;
                    }
                }
                GameEvent::EnemySpotted { unit } => {
                    // `UnitInfo::SpotByTeam` → `RadarPing`
                    // (`unitinfo.cpp:2833-2834/3711-3717`) →
                    // `GameManager_NotifyEvent(this, 0)` (`game_manager.cpp:3458`):
                    // the `MESSAGE_BOX_NOTICE` «Enemy %s in radar range.» at the top
                    // of the map, and the same line in the log. `enemy_halt` is what
                    // stopped the moving unit (`access.cpp:827-868`).
                    let Some((spotted_type, spotted_grid)) = self
                        .state_ref()
                        .unit(unit)
                        .map(|spotted| (spotted.unit_type, spotted.grid))
                    else {
                        continue;
                    };

                    let message = panels::enemy_spotted_message(spotted_type);
                    // `GameManager_NotifyEvent` records the unit *and* its
                    // position for F1 (`GameManager_UnknownUnit3` /
                    // `GameManager_SpottedEnemyPosition`, `:3453-3456`).
                    self.hud.spotted = Some(crate::hud::SpottedTarget {
                        unit: Some(unit),
                        grid: spotted_grid,
                    });
                    self.hud.push_log(message.clone());
                    self.hud.set_notice(message, NoticeKind::EnemySpotted);

                    // `RadarPing` is played for a spotted unit in the player's
                    // radar range; the advisor voice `V_M070` only when the unit
                    // is **outside** the map view (`game_manager.cpp:3465-3467`
                    // plus the 5 s notify timeout of `:3461`).
                    self.play_sfx(sfx::Sfx::RadarPing);

                    if !self.unit_inside_map_view(spotted_grid) {
                        self.play_sfx(sfx::Sfx::EnemySpotted);
                    }
                }
                GameEvent::Sabotage(report) => self.report_sabotage(report),
                GameEvent::SabotageFailed(report) => self.report_sabotage_failed(report),
                GameEvent::Combat(notice) => self.report_combat_notice(notice),
                GameEvent::ReactionFire { unit } => {
                    // `UnitsManager_ReactionsToEnemy` (`units_manager.cpp:4737`):
                    // the voice is for the player's own reaction, the reacting unit
                    // not selected, and off-screen.
                    let reacting = self
                        .state_ref()
                        .unit(unit)
                        .map(|unit| (unit.team, unit.grid));

                    if let Some((team, grid)) = reacting {
                        if team == self.state_ref().player_team()
                            && self.hud.selected != Some(unit)
                            && !self.unit_inside_map_view(grid)
                        {
                            self.play_sfx(sfx::Sfx::ReactionFire);
                        }
                    }
                }
                GameEvent::SubmarineSpotted { .. } => {
                    // `unitinfo.cpp:2836-2837`: an own submarine surfaced by an
                    // enemy is announced on the owner's client.
                    self.play_sfx(sfx::Sfx::SubmarineSpotted);
                }
                GameEvent::GoldEarned { team } => {
                    // `unitinfo.cpp:2924-2925`: `GameManager_PlayerTeam == team`.
                    if team == self.state_ref().player_team() {
                        self.play_sfx(sfx::Sfx::GoldEarned);
                    }
                }
                GameEvent::AmmoLow { unit } => {
                    // `unitinfo.cpp:2943-2944`: the event itself is reported for the
                    // player's units; the voice requires the unit to be selected.
                    if self.hud.selected == Some(unit) {
                        self.play_sfx(sfx::Sfx::AmmoLow);
                    }
                }
                GameEvent::EnemyEcosphere { team } => {
                    // `unitinfo.cpp:2933-2935`: `V_M098 + team * 2`.
                    self.play_sfx(sfx::Sfx::TeamVoice {
                        event: sfx::TeamVoiceEvent::EnemyEcosphere,
                        team,
                    });
                }
                _ => {}
            }
        }

        if self.unit_sounds.len() > MAX_QUEUED {
            let excess = self.unit_sounds.len() - MAX_QUEUED;
            self.unit_sounds.drain(0..excess);
        }

        added
    }
    /// The notification of a successful capture/disable — the two sides of
    /// `GameManager_NotifyEvent` (`game_manager.cpp:3445-3527`).
    ///
    /// * the attacker's client: «%s has been captured!» (`_(3206)`, `V_M243`) /
    ///   «%s has been disabled!» (`_(20c3)`, `V_M249`);
    /// * the victim's client: «Enemy unit captured.» (`_(8c00)`, `V_M239`) /
    ///   «Enemy unit disabled for %i turns.» (`_(ea13)`/`_(836d)`, `V_M244`,
    ///   `units_manager.cpp:4418-4433`).
    ///
    /// `PlayVoice(id1, id2)` picks one of the male/female variants at random in C++;
    /// the port always plays the first id of the range (audio is presentation only).
    pub(crate) fn report_sabotage(&mut self, report: max_core::game::SabotageReport) {
        let player = self.state_ref().player_team();
        let name = crate::buildmenu::unit_name(report.unit_type);

        let (message, voice, notice) = if report.attacker == player {
            // `GameManager_NotifyEvent` appends « Press F1.» to every event string
            // whose unit is still known (`_(c719)`, `game_manager.cpp:3518-3520`).
            if report.captured {
                (
                    format!("{name} has been captured! Press F1."),
                    sfx::Sfx::CaptureAttacker,
                    NoticeKind::EnemyUnitCaptured,
                )
            } else {
                (
                    format!("{name} has been disabled! Press F1."),
                    sfx::Sfx::DisableAttacker,
                    NoticeKind::EnemyUnitDisabled,
                )
            }
        } else if report.team == player {
            if report.captured {
                (
                    "Enemy unit captured.".to_string(),
                    sfx::Sfx::CaptureVictim,
                    NoticeKind::OwnUnitCaptured,
                )
            } else if report.turns <= 1 {
                (
                    "Enemy unit disabled for 1 turn.".to_string(),
                    sfx::Sfx::DisableVictim,
                    NoticeKind::OwnUnitDisabled,
                )
            } else {
                (
                    format!("Enemy unit disabled for {} turns.", report.turns),
                    sfx::Sfx::DisableVictim,
                    NoticeKind::OwnUnitDisabled,
                )
            }
        } else {
            // Neither the saboteur's nor the victim's player: the oracle draws no
            // message (`GameManager_PlayerTeam` gates both branches).
            return;
        };

        self.push_sabotage_notice(message, notice);
        self.play_sfx(voice);
    }
    /// The notification of a **failed** capture/disable — the two sides of
    /// `UnitsManager_AttemptStealthAction` (`units_manager.cpp:4287-4332`).
    ///
    /// * the saboteur's client: «Unable to capture enemy unit.» / «Unable to disable
    ///   enemy unit.» (`_(1141)`/`_(1c5c)`/`_(f876)`/`_(a939)`); the **revealed**
    ///   attempt is voiced with `V_M007`, the already-disabled target is silent
    ///   (`:4287-4299`, `:4316-4327`);
    /// * the victim's client: «Attempt to capture %s!» / «Attempt to disable %s!»
    ///   (`_(f900)`/`_(eb6c)`) with `V_M012`, only for a revealed attempt
    ///   (`GameManager_NotifyEvent(parent, 4 | 5)`, `game_manager.cpp:3503-3520`);
    ///   the already-disabled target is not reported to the victim;
    /// * a third party hears nothing.
    pub(crate) fn report_sabotage_failed(&mut self, report: max_core::game::SabotageFailureReport) {
        let player = self.state_ref().player_team();

        if report.attacker == player {
            let message = if report.captured {
                "Unable to capture enemy unit."
            } else {
                "Unable to disable enemy unit."
            };

            self.push_sabotage_notice(message.to_string(), NoticeKind::SabotageFailed);

            if !report.already_disabled {
                self.play_sfx(sfx::Sfx::SabotageFailedAttacker);
            }
        } else if report.team == player && !report.already_disabled {
            let name = crate::buildmenu::unit_name(report.unit_type);
            let message = if report.captured {
                format!("Attempt to capture {name}! Press F1.")
            } else {
                format!("Attempt to disable {name}! Press F1.")
            };

            self.push_sabotage_notice(message, NoticeKind::SabotageAttempt);
            self.play_sfx(sfx::Sfx::SabotageAttemptVictim);
        }
    }
    /// Draws one sabotage message: the log line and the top notification of its
    /// owner class (`MessageManager_DrawMessage`, `GameManager_NotifyEvent`).
    fn push_sabotage_notice(&mut self, message: String, kind: NoticeKind) {
        self.hud.push_log(message.clone());
        self.hud.set_notice(message, kind);
    }
    /// Draws one combat notice of `UnitInfo::AttackUnit` (`unitinfo.cpp:1594-1610`,
    /// `GameManager_NotifyEvent(unit, 1)`, `game_manager.cpp:3473-3487`).
    ///
    /// The victim sees «%s under attack!» / «%s has been destroyed!» with the
    /// oracle's « Press F1.» suffix and the unit becomes the F1 target
    /// (`GameManager_UnknownUnit3`, `:3453-3456`). A client that sees the destroyed
    /// enemy gets «Enemy %s at [x,y] destroyed.» instead (1-based coordinates,
    /// `_(e6d7)`), in the informational class.
    fn report_combat_notice(&mut self, notice: max_core::game::CombatNotice) {
        use max_core::game::CombatNoticeKind;

        let name = crate::buildmenu::unit_name(notice.unit_type);
        let (message, kind) = match notice.kind {
            CombatNoticeKind::OwnUnderAttack => (
                format!("{name} under attack! Press F1."),
                NoticeKind::OwnUnitUnderAttack,
            ),
            CombatNoticeKind::OwnDestroyed => (
                format!("{name} has been destroyed! Press F1."),
                NoticeKind::OwnUnitDestroyed,
            ),
            CombatNoticeKind::EnemyDestroyed => (
                format!(
                    "Enemy {name} at [{},{}] destroyed.",
                    notice.grid.x + 1,
                    notice.grid.y + 1
                ),
                NoticeKind::EnemyUnitDestroyed,
            ),
        };

        if !matches!(notice.kind, CombatNoticeKind::EnemyDestroyed) {
            // `GameManager_NotifyEvent` records the unit and its position for F1
            // before drawing the message (`game_manager.cpp:3453-3456`).
            self.hud.spotted = Some(crate::hud::SpottedTarget {
                unit: notice.unit,
                grid: notice.grid,
            });
        }

        // `GameManager_NotifyEvent(unit, 1)` (`game_manager.cpp:3477-3485`): the
        // victim's own event is voiced only when the unit is **outside** the map
        // view — `V_M229` while it lives, `V_M234` once destroyed.
        if !self.unit_inside_map_view(notice.grid) {
            match notice.kind {
                CombatNoticeKind::OwnUnderAttack => self.play_sfx(sfx::Sfx::UnderAttack),
                CombatNoticeKind::OwnDestroyed => self.play_sfx(sfx::Sfx::UnitDestroyed),
                CombatNoticeKind::EnemyDestroyed => {}
            }
        }

        self.hud.push_log(message.clone());
        self.hud.set_notice(message, kind);
    }
    /// Takes the facade events for the presentation music layer (D2).
    ///
    /// The music director reads [`GameEvent`]s only — it never gets a [`StateRef`] or the
    /// universe itself, so it cannot mutate the simulation. The cursor is a dedicated
    /// position in the facade event buffer (owner decision 6): draining it here does not
    /// steal the combat sounds or the turn notices, and the buffer is not part of
    /// `snapshot_bytes`/CRC.
    pub fn take_music_events(&mut self) -> Vec<GameEvent> {
        // Disjoint field borrows: the music cursor and the facade.
        self.music_events.drain(&mut self.universe)
    }
    /// Takes the combat sounds accumulated since the previous call.
    ///
    /// The frame loop must drain the queue once per **frame** through
    /// [`Self::present_combat_audio`]: draining it from an input-event loop (as
    /// the UI once did) defers every shot to the next mouse/key event.
    pub fn take_unit_sounds(&mut self) -> Vec<sfx::CombatSfx> {
        std::mem::take(&mut self.unit_sounds)
    }
    /// Queues the engine/building/turret sounds of the selected unit for this tick.
    ///
    /// Oracle: `SoundManager::PlaySfx(unit, SfxType)` is called for
    /// `GameManager_SelectedUnit` only — `UnitInfo::Move` (`unitinfo.cpp:1749-1758`),
    /// `UnitsManager_ProcessOrderBuild` (`units_manager.cpp:2856-2872`) and
    /// `ORDER_STATE_ATTACK_BEGINNING` (`:2817-2822`). The tags and volumes come from
    /// `SC_UNITS` ([`sfx::unit_sound`]); the state machine is
    /// [`unitsfx::SelectedUnitSounds`]. Presentation only.
    pub fn collect_selected_unit_sounds(&mut self) -> usize {
        const MAX_QUEUED: usize = 64;

        let selected = self.hud.selected;
        let camera = sfx::CameraAttenuation::for_viewport(&self.map_viewport());
        let update = self
            .unit_sfx
            .update(self.universe.snapshot(), selected, Some(camera));
        let added = update.plays.len();

        self.unit_loop = update.looping;
        self.unit_loop_restart = update.restart;
        self.unit_sounds.extend(update.plays);

        if self.unit_sounds.len() > MAX_QUEUED {
            let excess = self.unit_sounds.len() - MAX_QUEUED;
            self.unit_sounds.drain(0..excess);
        }

        added
    }
    /// Current combat sound queue (for tests/QA).
    pub fn unit_sounds(&self) -> &[sfx::CombatSfx] {
        &self.unit_sounds
    }
    /// The persistent loop of the selected unit that must keep sounding
    /// (`idle`/`drive`/`building`), with the camera-attenuated gain of the frame.
    pub fn unit_loop(&self) -> Option<sfx::CombatSfx> {
        self.unit_loop
    }
    /// Plays the combat sounds of the frame that has just been simulated.
    ///
    /// Oracle: `UnitInfo::PrepareFire` (`unitinfo.cpp:4725`) calls
    /// `PlaySfx(this, Unit::SFX_TYPE_FIRE)` **synchronously**, a few lines before it
    /// draws the firing frame (`DrawSpriteFrame(unit_angle + firing_image_base)`,
    /// `unitinfo.cpp:4730-4745`), so the gunshot and the flash belong to one frame.
    /// `PlaySfx` only queues a `SoundJob`, which the background process starts on
    /// the same frame's message pump (`process_bk`, `input.cpp:326`/`gnw.c:909` →
    /// `SoundManager::ProcessJobs`, `sound_manager.cpp:646/680`) and never on a
    /// game input event.
    ///
    /// The port keeps the simulation free of the audio device (DESIGN §6.1): the
    /// tick accumulates [`max_core::game::UnitSound`]s, and the driver hands them
    /// to the device here — once per frame, after the fixed-step ticks of the frame
    /// and before that frame is drawn, so the shot is heard with its flash.
    /// Returns the number of clips submitted to the device.
    pub fn present_combat_audio(&mut self, audio: &mut crate::audio::AudioPlayer) -> usize {
        let enabled = self.sound_enabled();
        let mut submitted = 0;

        for sound in self.take_unit_sounds() {
            if enabled && audio.play_gain(sound.tag, crate::audio::PlayMode::Once, sound.gain) {
                submitted += 1;
            }
        }

        // The persistent unit loop — `SoundManager::m_sfx` (`sound_manager.cpp:783-789`):
        // `PlaySfx` starts it only on a kind change (`:431`), and
        // `UpdateSfxPosition` (`:496-539`) re-applies its positional volume every
        // camera move, so an unchanged loop only gets a new gain.
        match (enabled, self.unit_loop) {
            (true, Some(unit_loop)) => {
                let restart =
                    self.unit_loop_restart || audio.unit_loop_name() != Some(unit_loop.tag);

                if restart {
                    if audio.play_unit_loop(unit_loop.tag, unit_loop.gain) {
                        submitted += 1;
                    }
                } else {
                    audio.set_unit_loop_gain(unit_loop.gain);
                }
            }
            _ => {
                if audio.unit_loop_name().is_some() {
                    audio.stop_unit_loop();
                }
            }
        }

        self.unit_loop_restart = false;

        submitted
    }
}
