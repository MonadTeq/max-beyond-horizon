//! The build menu bridge into the application session (`App<D>`).
//!
//! Split from `buildmenu` under HR-2.2; behaviour-neutral.

use super::*;

impl<D: max_core::universe::Dispatcher> crate::App<D> {
    /// Modal input of `BuildMenu` (C++ `AbstractBuildMenu::Run`).
    ///
    /// `None` — the screen is not open (input goes to the HUD). While the screen is open, the map and
    /// the order panels do not receive input: `GameManager_DisableMainMenu`.
    pub fn build_menu_input(&mut self, event: crate::ui::InputEvent) -> Option<BuildMenuAction> {
        let mut menu = self.build_menu.take()?;

        let action = match event {
            crate::ui::InputEvent::MouseMove(x, y) => {
                self.hud.mouse_position = Some((x, y));
                BuildMenuAction::None
            }
            crate::ui::InputEvent::MouseClick(x, y) => menu.click(self.state_ref(), x, y),
            crate::ui::InputEvent::MouseRelease(..) => BuildMenuAction::None,
            // The double-click flag belongs to the map press and is consumed before a
            // modal screen sees it; the arm keeps the match exhaustive.
            crate::ui::InputEvent::MouseDoubleClick(..) => BuildMenuAction::None,
            // In C++ the right click is not assigned in the menu (`ProcessKey` does not catch
            // `RMB`); here it closes the screen, like `Esc`.
            crate::ui::InputEvent::RightClick(..) => BuildMenuAction::Close,
            crate::ui::InputEvent::Key(key) => menu.key(self.state_ref(), key),
            // The wheel scrolls the active list by one row per notch (no oracle wheel
            // path; the C++ row scroll of `UnitTypeSelector` — see
            // [`BuildMenu::wheel`]).
            crate::ui::InputEvent::MouseWheel(notches) => menu.wheel(notches),
        };

        self.build_menu = Some(menu);
        Some(action)
    }

    /// `Build()` — commit the order (`Done`/Enter).
    ///
    /// Returns a line for the HUD log: what to build or why it is impossible.
    ///
    /// A mobile builder and a building (`MobileBuildMenu::Build`, C++
    /// `(base_unit.GetFlags() & BUILDING)`) — the builder is **frozen at once** by
    /// `ORDER_BUILD`/`ORDER_STATE_SELECT_SITE` (`buildmenu.cpp:921`) and the site
    /// selection mode opens; the site cell is placed by
    /// [`crate::App::confirm_build_site`] on LMB. A factory (and the engineer's
    /// non-buildings) go the former way — straight into the queue.
    pub fn commit_build_menu(&mut self, channel: SessionChannel) -> Option<String> {
        self.commit_build_menu_with(channel, false)
    }

    /// `Build()` with the `event_click_path_build` flag (`Path` for the engineer):
    /// `force_path` opens the site selection also for the 1×1 build.
    pub fn commit_build_menu_path(&mut self, channel: SessionChannel) -> Option<String> {
        self.commit_build_menu_with(channel, true)
    }

    /// The common path `MobileBuildMenu::Build`/`AbstractBuildMenu::Build`.
    pub fn commit_build_menu_with(
        &mut self,
        channel: SessionChannel,
        force_path: bool,
    ) -> Option<String> {
        let mut menu = self.build_menu.take()?;

        // `UnitsManager_IssueBuildOrder`: there must be a passable 2×2
        // anchor next to the builder, otherwise `BuildMenu` stays open with
        // the message "Invalid square" (`_(1031)`).
        if let Some((unit_type, build_rate)) =
            menu.site_selection_target(self.state_ref(), force_path)
        {
            self.build_menu = Some(menu);

            match self.open_build_site(unit_type, build_rate, channel) {
                Ok(()) => {
                    let site = self.build_site.as_ref().map(|site| site.anchor);
                    let (x, y) = site.map_or((0, 0), |site| (site.x, site.y));

                    return Some(format!(
                        "Build: {} — choose a site (ghost at {x},{y}; LMB places, Esc/RMB cancels)",
                        unit_name(unit_type)
                    ));
                }
                Err(error) => {
                    let Some(menu) = self.build_menu.as_mut() else {
                        return Some(error.message().to_string());
                    };
                    // `MobileBuildMenu::Build` (`buildmenu.cpp:903-906`): a refusal keeps
                    // the screen open and spawns no tape, so no ghost/site appears.
                    menu.status = format!("{} ({})", error.message(), unit_name(unit_type));

                    return Some(menu.status.clone());
                }
            }
        }

        let command = menu.command(self.state_ref());
        let status = menu.status.clone();
        let head = menu.queue.first().copied().or_else(|| menu.selected_type());
        let build_rate = menu.build_rate;
        let queue_len = menu.queue.len();
        let factory = menu.factory;
        let team = menu.team;
        let builder = menu.unit;
        self.build_menu = Some(menu);

        match command {
            Some(command) => {
                if channel.is_lockstep() {
                    self.hud.pending.push(command);
                } else {
                    // B2/B3 audit: the command channel — the `ORDER_BUILD` command is
                    // the only mutation path; the demo applies it immediately because
                    // there is no session driver (`apply_now` ≡ `submit` + `tick`,
                    // gate `tests/channel_equivalence.rs`).
                    self.apply_immediate(command);
                }

                // The order left the screen: the camera returns to the builder or
                // the production building (owner decision 2026-12-01, see
                // [`crate::App::close_build_menu`]).
                self.close_build_menu();

                Some(match head {
                    // `MobileBuildMenu::Build` (`buildmenu.cpp:936-947`): the mobile
                    // builder has issued the order, and the message names the instance
                    // the next produced unit will carry — the team counter **before**
                    // the deployment increments it (`DeployUnit`,
                    // `units_manager.cpp:2377-2379`):
                    // `"%s %i will be available in %i turns."` (three gender variants
                    // of `_(fa62)/(9eb5)/(01fa)`, identical in en-US).
                    Some(unit_type) if !factory => {
                        let state = self.state_ref();
                        let counter = state
                            .teams()
                            .get(team.0 as usize)
                            .map(|info| info.team_unit_counter(unit_type as u16))
                            .unwrap_or(1);
                        let turns = state
                            .unit(builder)
                            .map(|unit| {
                                state
                                    .turns_and_consumption(
                                        unit,
                                        unit_type,
                                        i32::from(build_rate.max(1)),
                                    )
                                    .0
                            })
                            .unwrap_or(0);

                        format!(
                            "{} {counter} will be available in {turns} turns.",
                            unit_name(unit_type)
                        )
                    }
                    Some(unit_type) => format!(
                        "Build order: {} ({queue_len} in queue, {build_rate}x)",
                        unit_name(unit_type)
                    ),
                    None => "Build order".to_string(),
                })
            }
            None => Some(status),
        }
    }

    /// Selection of a list row in the open menu (QA/mouse).
    pub fn build_menu_select(&mut self, index: usize) -> bool {
        let Some(menu) = self.build_menu.as_mut() else {
            return false;
        };
        let before = menu.selected;
        menu.select(index);
        menu.selected != before || index < menu.unit_types.len()
    }

    /// `AddSelection` (`Build` for a factory).
    pub fn build_menu_add(&mut self) -> bool {
        let Some(mut menu) = self.build_menu.take() else {
            return false;
        };
        let added = menu.add_to_queue();
        self.build_menu = Some(menu);
        added
    }

    /// `RemoveSelection` (`Delete`).
    pub fn build_menu_delete(&mut self) -> bool {
        let Some(mut menu) = self.build_menu.take() else {
            return false;
        };
        let removed = menu.remove_from_queue();
        self.build_menu = Some(menu);
        removed
    }

    /// 1×/2×/4× speed selection.
    pub fn build_menu_set_rate(&mut self, rate: u16) -> bool {
        let Some(mut menu) = self.build_menu.take() else {
            return false;
        };
        let applied = menu.set_rate(self.state_ref(), rate);
        self.build_menu = Some(menu);
        applied
    }

    /// `Repeat` (factory only).
    pub fn build_menu_toggle_repeat(&mut self) -> bool {
        let Some(menu) = self.build_menu.as_mut() else {
            return false;
        };
        menu.toggle_repeat()
    }

    /// List arrows (`true` — down).
    pub fn build_menu_step(&mut self, down: bool) -> bool {
        let Some(menu) = self.build_menu.as_mut() else {
            return false;
        };
        menu.page_list(down);
        true
    }

    /// Queue arrows (`true` — down).
    pub fn build_menu_queue_step(&mut self, down: bool) -> bool {
        let Some(menu) = self.build_menu.as_mut() else {
            return false;
        };
        menu.page_queue(down);
        true
    }

    /// Queue of the open menu (a copy).
    pub fn build_menu_queue(&self) -> Vec<UnitType> {
        self.build_menu
            .as_ref()
            .map(|menu| menu.queue.clone())
            .unwrap_or_default()
    }
}
