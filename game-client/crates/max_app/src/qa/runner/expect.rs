//! Assertion helpers: expectations, screen labels and team names.
//!
//! Split from `qa::runner` under HR-2.2; behaviour-neutral.

use super::*;

impl QaRunner {
    /// State of the mobilization screen, if it is open now.
    pub(crate) fn mobilization(&self) -> Option<&crate::mobilize::Mobilization> {
        match &self.screen {
            Screen::PreGame(flow) => match &flow.stage {
                crate::pregame::PreGameStage::Mobilize(mobilization) => Some(mobilization),
                _ => None,
            },
            _ => None,
        }
    }
    pub(crate) fn expect(
        &mut self,
        ok: bool,
        description: String,
        actual: String,
    ) -> Result<Flow, String> {
        if ok {
            self.detail = Some(actual);
            Ok(Flow::Continue)
        } else {
            Err(format!("assert {description}: фактически {actual}"))
        }
    }
    /// Check of the number from the open extraction allocation dialog.
    pub(crate) fn check_alloc_value(
        &mut self,
        label: &str,
        cmp: crate::qa::script::Cmp,
        expected: i32,
        value: impl Fn(&crate::allocmenu::AllocMenu) -> i32,
    ) -> Result<Flow, String> {
        let actual = self.app.alloc_menu().map(value);

        match actual {
            Some(actual) => self.expect(
                cmp.test(i64::from(actual), i64::from(expected)),
                format!("{label}{}{expected}", cmp.as_str()),
                format!("{label}={actual}"),
            ),
            None => Err(format!("assert {label}: диалог распределения не открыт")),
        }
    }
    /// Check of the complex stock (`Complex::raw/...`).
    ///
    /// The complex — of the selected unit, otherwise the first complex of the player team
    /// ([`crate::App::economy_complex`]): after the turn change the selection is cleared,
    /// but the mine complex stock still needs to be checked.
    pub(crate) fn check_complex_value(
        &mut self,
        label: &str,
        cmp: crate::qa::script::Cmp,
        expected: i32,
        value: impl Fn(&max_core::team::Complex) -> i32,
    ) -> Result<Flow, String> {
        let team = self.app.player_team();
        let complex = self
            .app
            .economy_complex()
            .and_then(|id| self.app.state_ref().complex(team, id));

        match complex {
            Some(complex) => {
                let actual = value(complex);
                self.expect(
                    cmp.test(i64::from(actual), i64::from(expected)),
                    format!("{label}{}{expected}", cmp.as_str()),
                    format!("{label}={actual}"),
                )
            }
            None => Err(format!("assert {label}: у команды {team:?} нет комплексов")),
        }
    }
    pub(crate) fn require_screen(
        &mut self,
        expected: ScreenName,
        what: &str,
    ) -> Result<Flow, String> {
        if self.screen_matches(expected) {
            self.detail = Some(format!("screen={}", self.screen_label()));
            Ok(Flow::Continue)
        } else {
            Err(format!(
                "{what}: ожидался экран {}, сейчас {}",
                expected.as_str(),
                self.screen_label()
            ))
        }
    }
    pub(crate) fn setup_screen(&self) -> Option<SetupScreen> {
        match &self.screen {
            Screen::LocalSetup(form) => Some(form.screen),
            _ => None,
        }
    }
    /// Whether the selected unit shows the firing frame.
    ///
    /// Not only the recoil counter is checked (`UnitInfo::PrepareFire`,
    /// `firing_recoil_frames`), but also that the renderer chose exactly the frame
    /// `firing_image_base` from `D_*` — i.e. the flash is visible in the current frame.
    pub(crate) fn firing_frame_drawn(&self) -> bool {
        let Some(unit) = self
            .app
            .hud()
            .selected
            .and_then(|id| self.app.state_ref().unit(id))
        else {
            return false;
        };

        if !crate::render::firing_frame_active(unit) {
            return false;
        }

        let Some(info) = self
            .app
            .assets()
            .and_then(|assets| assets.sprite(unit.unit_type))
            .and_then(|sprite| sprite.frame_info)
        else {
            return false;
        };

        crate::render::firing_body_frame_index(&info, unit, unit.angle).is_some()
            || crate::render::firing_turret_frame_index(&info, unit).is_some()
    }
    pub(crate) fn screen_matches(&self, expected: ScreenName) -> bool {
        match (&self.screen, expected) {
            (Screen::MainMenu, ScreenName::MainMenu) => true,
            (Screen::JoinList { .. }, ScreenName::JoinList) => true,
            (Screen::CreateForm(_), ScreenName::CreateForm) => true,
            (Screen::MultiplayerMenu, ScreenName::MultiplayerMenu) => true,
            (Screen::NetworkMenu(_), ScreenName::NetworkMenu) => true,
            (Screen::NetworkOptions { .. }, ScreenName::Options) => true,
            (Screen::ClanSelect { .. }, ScreenName::Clan) => true,
            (Screen::NewGameMenu { .. }, ScreenName::NewGameMenu) => true,
            (Screen::MissionSelect(_), ScreenName::MissionSelect) => true,
            // The `NetworkMenu` `Scenarios` list is the same `GameSetupMenu`
            // (`MISSION_CATEGORY_MULTI_PLAYER_SCENARIO`), opened over the party
            // screen (`EventScenarioButton`, `networkmenu.cpp:474-509`).
            (Screen::NetworkScenario { .. }, ScreenName::MissionSelect) => true,
            (Screen::Introduction(_), ScreenName::Introduction) => true,
            (Screen::Credits(_), ScreenName::Credits) => true,
            (Screen::GameOver, ScreenName::GameOver) => true,
            (Screen::MissionStory(_), ScreenName::Story) => true,
            (Screen::InSession { .. }, ScreenName::InGame) => true,
            (Screen::LocalSetup(_), ScreenName::LocalSetup) => true,
            (Screen::LocalSetup(form), ScreenName::Options) => form.screen == SetupScreen::Options,
            (Screen::LocalSetup(form), ScreenName::Planet) => form.screen == SetupScreen::Planet,
            (Screen::LocalSetup(form), ScreenName::Players) => form.screen == SetupScreen::Players,
            (Screen::LocalSetup(form), ScreenName::Clan) => form.screen == SetupScreen::Clan,
            (Screen::PreGame(flow), ScreenName::Mobilize) => {
                matches!(flow.stage, crate::pregame::PreGameStage::Mobilize(_))
            }
            (Screen::PreGame(flow), ScreenName::Landing) => {
                matches!(flow.stage, crate::pregame::PreGameStage::Landing(_))
            }
            (Screen::Help { .. }, ScreenName::Help) => true,
            (Screen::Preferences(_), ScreenName::Preferences) => true,
            (Screen::SaveLoad { .. }, ScreenName::SaveLoad) => true,
            (Screen::Help { screen, .. }, _) => match screen.as_ref() {
                Screen::LocalSetup(form) => match expected {
                    ScreenName::LocalSetup => true,
                    ScreenName::Options => form.screen == SetupScreen::Options,
                    ScreenName::Planet => form.screen == SetupScreen::Planet,
                    ScreenName::Players => form.screen == SetupScreen::Players,
                    ScreenName::Clan => form.screen == SetupScreen::Clan,
                    _ => false,
                },
                Screen::Preferences(_) => expected == ScreenName::Preferences,
                Screen::ClanSelect { .. } => expected == ScreenName::Clan,
                Screen::PreGame(flow) => match expected {
                    ScreenName::Mobilize => {
                        matches!(flow.stage, crate::pregame::PreGameStage::Mobilize(_))
                    }
                    ScreenName::Landing => {
                        matches!(flow.stage, crate::pregame::PreGameStage::Landing(_))
                    }
                    _ => false,
                },
                _ => false,
            },
            _ => false,
        }
    }
    pub(crate) fn screen_label(&self) -> &'static str {
        match &self.screen {
            Screen::MainMenu => "MainMenu",
            Screen::JoinList { .. } => "JoinList",
            Screen::CreateForm(_) => "CreateForm",
            Screen::MultiplayerMenu => "MultiplayerMenu",
            Screen::NetworkMenu(_) => "NetworkMenu",
            Screen::NetworkOptions { .. } => "Options",
            Screen::ClanSelect { .. } => "Clan",
            Screen::NewGameMenu { .. } => "NewGameMenu",
            Screen::MissionSelect(_) => "MissionSelect",
            Screen::NetworkScenario { .. } => "MissionSelect",
            Screen::Introduction(_) => "Introduction",
            Screen::Credits(_) => "Credits",
            Screen::GameOver => "GameOver",
            Screen::MissionStory(_) => "MissionStory",
            Screen::InSession { .. } => "InGame",
            Screen::Help { .. } => "Help",
            Screen::Preferences(_) => "Preferences",
            Screen::SaveLoad { .. } => "SaveLoad",
            Screen::LocalSetup(form) => match form.screen {
                SetupScreen::Options => "Options",
                SetupScreen::Planet => "Planet",
                SetupScreen::Players => "Players",
                SetupScreen::Clan => "Clan",
            },
            Screen::PreGame(flow) => match &flow.stage {
                crate::pregame::PreGameStage::Mobilize(_) => "Mobilize",
                crate::pregame::PreGameStage::Landing(_) => "Landing",
                crate::pregame::PreGameStage::Finished => "PreGame",
            },
        }
    }
    pub(crate) fn phase_name(&self) -> Option<PhaseName> {
        self.app.local().map(|local| match local.phase {
            LocalPhase::PlayerTurn => PhaseName::PlayerTurn,
            LocalPhase::AiTurn(_) => PhaseName::AiTurn,
            LocalPhase::Advancing => PhaseName::Advancing,
            LocalPhase::Finished => PhaseName::Finished,
        })
    }
    pub(crate) fn phase_label(&self) -> String {
        match self.app.local() {
            Some(local) => match local.phase {
                LocalPhase::PlayerTurn => "PlayerTurn".to_string(),
                LocalPhase::AiTurn(team) => format!("AiTurn({})", self.team_name(team)),
                LocalPhase::Advancing => "Advancing".to_string(),
                LocalPhase::Finished => "Finished".to_string(),
            },
            None => "нет партии".to_string(),
        }
    }
    pub(crate) fn notice_label(&self) -> String {
        match self.app.local_notice() {
            Some(notice) => self.team_name(notice.team).to_string(),
            None => "none".to_string(),
        }
    }
    pub(crate) fn team_name(&self, team: TeamId) -> String {
        crate::local::team_name(team).to_string()
    }
    pub(crate) fn last_log_line(&self) -> String {
        self.app
            .hud()
            .log
            .lines()
            .last()
            .cloned()
            .unwrap_or_default()
    }
}
