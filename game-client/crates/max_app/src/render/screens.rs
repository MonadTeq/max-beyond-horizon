//! Drawing of the window screens and status messages.
//!
//! Split from `render` under HR-2.2; behaviour-neutral.

use super::*;

impl<D: Dispatcher> App<D> {
    /// The HD [`App::draw_status_message`]: the message box laid out and drawn
    /// at the render scale with the HD `Font5` atlas (`R6`).
    ///
    /// With an HD atlas that is the exact `×S` upscale of the original bitmap
    /// this is byte-identical to the `×S` upscale of the 1:1 message box (the R6
    /// golden invariant): the metrics scale exactly, the box geometry is the
    /// `×S` of the logical one and the colour table is applied to the already
    /// upscaled pixels.
    pub(crate) fn draw_status_message_hd(
        &self,
        frame: &mut RgbaBuffer,
        area: PixelRect,
        fonts: &max_render::hd_text::HdFonts,
    ) {
        let Some(hint) = self.hud().hint.as_deref() else {
            return;
        };

        crate::panels::draw_notification_hd(
            frame,
            area,
            hint,
            self.hud().hint_style,
            fonts.font(max_render::text::GnwFontId::Font5),
        );
    }
    /// The owner notification above the map — which of the three classes (negative,
    /// informational, warning) is chosen by [`crate::hud::NoticeKind`].
    pub(crate) fn draw_status_message(&self, frame: &mut RgbaBuffer, area: PixelRect) {
        let Some(hint) = self.hud().hint.as_deref() else {
            return;
        };

        crate::panels::draw_notification(frame, area, hint, self.hud().hint_style);
    }
    /// Draws the unit command menu over the frame (C++ `GameManager_InitPopupButtons`).
    ///
    /// The buttons are the same `UNTBTN_U`/`UNTBTN_D` as in C++; the background is not filled:
    /// in the original the popup is drawn right over the map (the `WINDOW_POPUP_BUTTONS`
    /// window only limits the redraw area).
    pub(crate) fn draw_unit_menu(&self, frame: &mut RgbaBuffer) {
        let (Some(menu), Some(assets)) = (self.unit_menu(), self.assets()) else {
            return;
        };
        let palette = UiPalette::from_assets(assets)
            .or_else(|| assets.menu.as_ref().map(|menu| menu.palette));

        if let Some(palette) = palette {
            menu.draw(frame, assets, &palette);
        }
    }
    /// Draws the open repair shop slot list (`RepairShopMenu`, `DEPOTFRM`/`HANGRFRM`).
    ///
    /// A full-screen modal like `AllocMenu`: the window palette is the `FRAMEPIC`
    /// one (`Window::palette_from_image = false`), falling back to the menu palette.
    pub(crate) fn draw_repair_shop(&self, frame: &mut RgbaBuffer) {
        let (Some(menu), Some(assets)) = (self.repair_shop(), self.assets()) else {
            return;
        };
        let palette = UiPalette::from_assets(assets)
            .or_else(|| assets.menu.as_ref().map(|menu| menu.palette));

        if let Some(palette) = palette {
            // `SI_*`/`EI_*` pips of the slot statistics (`ReportStats_DrawRow`);
            // without the 1:1 chrome panels the rows fall back to no icons.
            let empty_icons = crate::panels::StatIcons::default();
            let icons = assets
                .panels
                .as_ref()
                .map_or(&empty_icons, |panels| &panels.stat_icons);

            let painted = menu.draw(
                frame,
                assets.repair_shop.as_deref(),
                &palette,
                self.state_ref(),
                icons,
            );

            // `GameManager_DrawTimer` (`game_manager.cpp:2141-2191`): the live turn
            // countdown is repainted over the topmost (full-screen) window on every
            // `GameManager_SyncTurnTimer` tick, i.e. over the shop modal. It is
            // absent while no turn timer runs (`GameManager_UpdateTurnTimer` set
            // `Remote_UpdatePauseTimer = false` for `0`).
            let seconds = self.turn_timer_seconds();

            if painted > 0 && seconds > 0 {
                crate::panels::draw_modal_turn_timer_at(
                    frame,
                    &palette,
                    seconds,
                    self.wide_layout().modal_turn_timer(),
                );
            }
        }
    }
    /// Draws the open reports screen (`ReportMenu`, `REP_FRME`).
    ///
    /// A full-screen modal like `UnitStats_Menu`: drawn after the map and the
    /// panels, before the help window (`ReportMenu_OnClick_Help` opens
    /// `HelpMenu_Menu("REPORTS_SETUP")` over it).
    pub(crate) fn draw_reports(&self, frame: &mut RgbaBuffer) {
        let (Some(menu), Some(assets)) = (self.reports(), self.assets()) else {
            return;
        };

        menu.draw(frame, assets, self.state_ref(), self.hud().selected);
    }
    /// Draws the open unit statistics window (`UnitStats_Menu`, `STATS`).
    ///
    /// The window covers the whole 640×480 frame, so it is drawn after the map
    /// and the panels; the help window (`?`/`Help`) is drawn after it, exactly
    /// like `HelpMenu_Menu("STATS_SETUP")` from `UnitStatsMenu::Run`.
    pub(crate) fn draw_unit_stats(&self, frame: &mut RgbaBuffer) {
        let (Some(menu), Some(assets)) = (self.unit_stats(), self.assets()) else {
            return;
        };
        let fallback = UiPalette::from_assets(assets)
            .or_else(|| assets.menu.as_ref().map(|menu| menu.palette));

        menu.draw(
            frame,
            assets.unit_stats.as_ref(),
            assets.cargo.as_ref(),
            fallback,
        );
    }
    /// Draws the open upgrades screen over the frame (P6).
    pub(crate) fn draw_upgrade_menu(&self, frame: &mut RgbaBuffer) {
        let (Some(menu), Some(assets)) = (self.upgrade_menu(), self.assets()) else {
            return;
        };

        menu.draw(frame, assets, self.state_ref());
    }
    /// Draws the open research screen over the frame (P7).
    pub(crate) fn draw_research_menu(&self, frame: &mut RgbaBuffer) {
        let (Some(menu), Some(assets)) = (self.research_menu(), self.assets()) else {
            return;
        };

        menu.draw(frame, assets, self.state_ref());
    }
    /// Draws the open mine extraction allocation dialog (C++ `AllocMenu`).
    pub(crate) fn draw_alloc_menu(&self, frame: &mut RgbaBuffer) {
        let (Some(menu), Some(assets)) = (self.alloc_menu(), self.assets()) else {
            return;
        };

        menu.draw(frame, assets);
    }
    /// Draws the open X-FER window (C++ `TransferMenu`, `XFERPIC`).
    pub(crate) fn draw_transfer_menu(&self, frame: &mut RgbaBuffer) {
        let (Some(menu), Some(assets)) = (self.transfer_menu(), self.assets()) else {
            return;
        };

        menu.draw(frame, assets, self.state_ref());
    }
    /// Draws the open `Preferences`/`Setup` dialog (C++ `OptionsMenu`).
    pub(crate) fn draw_preferences(&self, frame: &mut RgbaBuffer) {
        let (Some(dialog), Some(assets)) = (self.preferences_dialog(), self.assets()) else {
            return;
        };

        dialog.draw(frame, assets);
    }
    /// Draws the open help window over the frame (P7).
    ///
    /// The palette — the window palette (`FRAMEPIC`), like the other modal windows;
    /// if there is no chrome — the menu palette.
    pub(crate) fn draw_help(&self, frame: &mut RgbaBuffer) {
        let (Some(help), Some(assets)) = (self.help_screen(), self.assets()) else {
            return;
        };
        let fallback = UiPalette::from_assets(assets)
            .or_else(|| assets.menu.as_ref().map(|menu| menu.palette));

        help.draw(frame, assets.help.as_ref(), fallback);
    }
    /// Draws the open save/load window over the frame (P3).
    pub(crate) fn draw_save_load(&self, frame: &mut RgbaBuffer) {
        let (Some(menu), Some(assets)) = (self.save_load(), self.assets()) else {
            return;
        };

        menu.draw(frame, assets);
    }
    /// Draws the open debug quick-build panel (`QWKBUILD`).
    pub(crate) fn draw_quick_build(&self, frame: &mut RgbaBuffer) {
        let (Some(menu), Some(game_assets)) = (self.quick_build(), self.assets()) else {
            return;
        };
        let Some(quick) = game_assets.quick_build.as_deref() else {
            return;
        };

        menu.draw(frame, quick, game_assets);
    }
    /// Draws the open in-game chat window (`ChatMenu`, `CHATWNDO`).
    pub(crate) fn draw_chat_menu(&self, frame: &mut RgbaBuffer) {
        let Some(menu) = self.chat_menu() else {
            return;
        };

        menu.draw(
            frame,
            self.assets().and_then(|assets| assets.chat.as_deref()),
        );
    }
    /// Draws the desync popup over the frame (`DesyncMenu`, `desyncmenu.cpp`).
    pub(crate) fn draw_desync_menu(&self, frame: &mut RgbaBuffer) {
        let Some(menu) = self.desync_menu() else {
            return;
        };
        let fallback = self.assets().and_then(UiPalette::from_assets).or_else(|| {
            self.assets()
                .and_then(|assets| assets.menu.as_ref().map(|menu| menu.palette))
        });

        menu.draw(
            frame,
            self.assets().and_then(|assets| assets.help.as_ref()),
            self.assets().and_then(|assets| assets.transfer.as_ref()),
            fallback,
        );
    }
    /// Draws the quick save/load `OKCancelMenu` (C++ `OKCancelMenu`, S1.3) over the
    /// frame.
    pub(crate) fn draw_save_confirm(&self, frame: &mut RgbaBuffer) {
        let Some(confirm) = self.save_confirm() else {
            return;
        };
        let fallback = self.assets().and_then(UiPalette::from_assets).or_else(|| {
            self.assets()
                .and_then(|assets| assets.menu.as_ref().map(|menu| menu.palette))
        });

        confirm.draw(
            frame,
            self.assets().and_then(|assets| assets.help.as_ref()),
            self.assets().and_then(|assets| assets.transfer.as_ref()),
            fallback,
        );
    }
    /// Draws the match-exit confirmation (`OKCancelMenu` on `Esc`,
    /// `game_manager.cpp:5478`) over the frame.
    pub(crate) fn draw_exit_dialog(&self, frame: &mut RgbaBuffer) {
        let Some(dialog) = self.exit_dialog() else {
            return;
        };
        let fallback = self.assets().and_then(UiPalette::from_assets).or_else(|| {
            self.assets()
                .and_then(|assets| assets.menu.as_ref().map(|menu| menu.palette))
        });

        dialog.draw(
            frame,
            self.assets().and_then(|assets| assets.help.as_ref()),
            self.assets().and_then(|assets| assets.transfer.as_ref()),
            fallback,
        );
    }
    /// Draws the building self-destruct dialog (`UnitsManager_SelfDestructMenu`).
    pub(crate) fn draw_self_destruct(&self, frame: &mut RgbaBuffer) {
        let Some(menu) = self.self_destruct() else {
            return;
        };
        let fallback = self.assets().and_then(UiPalette::from_assets).or_else(|| {
            self.assets()
                .and_then(|assets| assets.menu.as_ref().map(|menu| menu.palette))
        });

        menu.draw(
            frame,
            self.assets().and_then(|a| a.self_destruct.as_ref()),
            fallback,
        );
    }
    /// Draws the pause dialog (`PauseMenu_Menu` → `DialogMenu`, `Alt+P`).
    pub(crate) fn draw_pause_dialog(&self, frame: &mut RgbaBuffer) {
        let Some(dialog) = self.pause_dialog() else {
            return;
        };
        let fallback = self.assets().and_then(UiPalette::from_assets).or_else(|| {
            self.assets()
                .and_then(|assets| assets.menu.as_ref().map(|menu| menu.palette))
        });

        dialog.draw(frame, self.assets().and_then(|a| a.help.as_ref()), fallback);
    }
    /// Draws the mission-goal modal (`game_manager.cpp:3898-3916`): the oracle's
    /// `MessageManager_DrawMessage(..., MESSAGE_BOX_MODAL)` is a `DialogMenu`.
    pub(crate) fn draw_goal_dialog(&self, frame: &mut RgbaBuffer) {
        let Some(dialog) = self.goal_dialog() else {
            return;
        };
        let fallback = self.assets().and_then(UiPalette::from_assets).or_else(|| {
            self.assets()
                .and_then(|assets| assets.menu.as_ref().map(|menu| menu.palette))
        });

        dialog.draw(frame, self.assets().and_then(|a| a.help.as_ref()), fallback);
    }
    /// Draws the open `BuildMenu` over the frame (P2).
    pub(crate) fn draw_build_menu(&self, frame: &mut RgbaBuffer) {
        let (Some(menu), Some(assets)) = (self.build_menu(), self.assets()) else {
            return;
        };

        menu.draw(frame, assets, self.state_ref(), self.hud().mouse_position);
    }
}
