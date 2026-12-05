//! Team driver selection: LLM and behavior-tree badges and status lines.
//!
//! Split from `setup` under HR-2.2; behaviour-neutral.

use super::*;

impl GameSetupForm {
    /// Offers the models of the `llm` section of `settings.jsonc` in the driver
    /// cycle (`ai-plugin-design.md` §6.3, N11).
    ///
    /// Called by the driver when the `Players` screen is opened; a form built by a
    /// test without the call keeps the no-LLM cycle (`builtin` → `plugin` → `bt-tree`).
    pub fn offer_llm_models(&mut self, providers: &max_ai_llm::SlotProviders) {
        self.llm_models = crate::llm::model_options(providers);
    }
    /// Applies the training-tree settings of `settings.jsonc` (cycle 6).
    ///
    /// Called by the driver when a setup screen is opened, next to
    /// [`Self::offer_llm_models`]: the `bt-tree` badge then shows the profile the
    /// match will play, and the match start passes the same profile to the driver.
    pub fn offer_bt_tree_settings(&mut self, bt_tree: crate::settings::BtTreeSettings) {
        self.bt_tree = bt_tree;
    }
    /// Applies an **explicit** training-tree strategy (the named strategy wins the
    /// clan). Kept as the test/`--strategy` entry point next to
    /// [`Self::offer_bt_tree_settings`].
    pub fn offer_bt_tree_profile(&mut self, profile: max_drivers::StrategyProfile) {
        self.bt_tree = crate::settings::BtTreeSettings::with_profile(profile);
    }
    /// The profile the `bt-tree` slot of `row` plays: the explicit strategy or the
    /// one the slot's clan implies (`analysis/glow-clan-landing.md` §2.1).
    pub fn bt_tree_profile_for(&self, row: usize) -> max_drivers::StrategyProfile {
        let clan = self
            .setup
            .team_clans
            .get(row)
            .copied()
            .unwrap_or(max_core::enums::TeamClan::Random);

        self.bt_tree.profile_for_clan(clan)
    }
    /// Cycles the driver of a `Computer` slot:
    /// `builtin` → `plugin` (scripted demo) → `bt-tree` (training tree) →
    /// `llm.<model>` (every configured model) → `builtin`
    /// (`ai-plugin-design.md` §6.3, `scripted-ai-training.md` §4.1; cycle 6 adds the
    /// training tree to the cycle).
    ///
    /// The setup screen keeps the original three buttons; the driver is a port-side
    /// option on top of the "Computer" role (the original has no plugin AI at all),
    /// and it is surfaced by the badge under the button and in the chrome status line
    /// instead of new art.
    pub fn cycle_team_driver(&mut self, row: usize) {
        if self.setup.team_types.get(row) != Some(&TeamKind::Computer) {
            return;
        }

        let current = self
            .setup
            .team_drivers
            .get(row)
            .and_then(|driver| driver.clone());

        let next = match current.as_ref().map(max_drivers::DriverId::as_str) {
            // No driver — the port's own AI; the first external driver is the plugin.
            None => Some(max_drivers::DriverId::new(max_drivers::SCRIPTED_DRIVER_ID)),
            // The scripted demo is the deterministic demo adapter; the training tree
            // follows it (cycle 6).
            Some(max_drivers::SCRIPTED_DRIVER_ID) => {
                Some(max_drivers::DriverId::new(max_drivers::BT_DRIVER_ID))
            }
            // The training tree: the LLM models follow.
            Some(max_drivers::BT_DRIVER_ID) => self
                .llm_models
                .first()
                .map(|option| max_drivers::DriverId::new(option.driver_id.clone())),
            // A configured LLM model: the next model, or back to the built-in AI.
            Some(id) => self
                .llm_models
                .iter()
                .position(|option| option.driver_id == id)
                .and_then(|index| self.llm_models.get(index + 1))
                .map(|option| max_drivers::DriverId::new(option.driver_id.clone())),
        };

        let label = match next.as_ref() {
            None => "builtin".to_string(),
            Some(id) if id.as_str() == max_drivers::SCRIPTED_DRIVER_ID => {
                "plugin (scripted demo)".to_string()
            }
            Some(id) if id.as_str() == max_drivers::BT_DRIVER_ID => {
                format!("bt-tree ({})", self.bt_tree_profile_for(row).slug())
            }
            Some(id) => {
                let model = self
                    .llm_models
                    .iter()
                    .find(|option| option.driver_id == id.as_str())
                    .map(|option| option.model.clone())
                    .unwrap_or_else(|| crate::llm::model_label(None, id));

                format!("llm ({model})")
            }
        };

        self.setup.set_team_driver(TeamId(row as u8), next);
        self.status = format!(
            "{}: driver {label}",
            crate::hotseat::team_display_name(TeamId(row as u8))
        );
    }
    /// State of the slot's driver for the on-screen badge: `None` — the slot is not
    /// a computer slot and has no driver choice.
    ///
    /// The badge under the `Computer` button is the visible half of the right-click
    /// choice (`ai-plugin-design.md` §6.3): it does not depend on `--debug-text`.
    /// For an LLM slot the badge is the **model name** (owner decision 2026-12-01).
    pub fn driver_badge(&self, row: usize) -> Option<DriverBadge> {
        if self.setup.team_types.get(row) != Some(&TeamKind::Computer) {
            return None;
        }

        let driver = self
            .setup
            .team_drivers
            .get(row)
            .and_then(|driver| driver.as_ref());

        let Some(driver) = driver else {
            return Some(DriverBadge {
                label: "builtin".to_string(),
                external: false,
            });
        };

        let label = if driver.as_str() == max_drivers::SCRIPTED_DRIVER_ID {
            "plugin".to_string()
        } else if driver.as_str() == max_drivers::BT_DRIVER_ID {
            // Cycle 6: the badge carries the strategy the match will play, so the
            // owner sees which training tree the slot fields (`bt-tree combined_arms`);
            // with no explicit strategy that is the one the slot's clan implies
            // (`analysis/glow-clan-landing.md` §2.3).
            format!("bt-tree {}", self.bt_tree_profile_for(row).slug())
        } else {
            self.llm_models
                .iter()
                .find(|option| option.driver_id == driver.as_str())
                .map(|option| option.model.clone())
                .unwrap_or_else(|| {
                    driver
                        .as_str()
                        .strip_prefix(crate::llm::LLM_DRIVER_PREFIX)
                        .unwrap_or(driver.as_str())
                        .to_string()
                })
        };

        Some(DriverBadge {
            label,
            external: true,
        })
    }
    /// Status line of the `Players` screen: the driver of every slot that has one.
    ///
    /// Drawn through [`draw_status`], i.e. only with `--debug-text`/`MAXBRH_DEBUG_TEXT`
    /// — the original screen has no such line and the golden frames must not change.
    pub fn driver_status_line(&self) -> String {
        let mut parts = Vec::new();

        for row in 0..LOCAL_TEAM_COUNT {
            let Some(driver) = self
                .setup
                .team_drivers
                .get(row)
                .and_then(|driver| driver.as_ref())
            else {
                continue;
            };

            let label = if driver.as_str() == max_drivers::BT_DRIVER_ID {
                format!("bt-tree {}", self.bt_tree_profile_for(row).slug())
            } else {
                crate::drivers::driver_label(driver)
            };

            parts.push(format!(
                "{}={}",
                crate::hotseat::team_display_name(TeamId(row as u8)),
                label
            ));
        }

        if parts.is_empty() {
            String::new()
        } else {
            format!("Drivers: {}", parts.join(", "))
        }
    }
}
