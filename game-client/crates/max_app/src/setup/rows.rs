//! Setup screen sections: options, planet, players and clan.
//!
//! Split from `setup` under HR-2.2; behaviour-neutral.

use super::*;

/// `GameConfigMenu` screen (1:1).
///
/// The panels follow `GameConfigMenu::DrawPanels` (`gameconfigmenu.cpp:328-343`):
/// `show_opponent` is the `Computer Opponent` panel (`GAME_CONFIG_MENU_GAME_MODE_1/2`)
/// and `show_economy` is the starting credit, resource levels and victory block
/// (`GAME_CONFIG_MENU_GAME_MODE_1/3`). A hidden panel keeps the `OPTNFRM`
/// background art, exactly like the oracle's `DrawBgPanel` early-outs.
pub(crate) fn draw_options(
    frame: &mut RgbaBuffer,
    menu: &MenuAssets,
    view: &OptionsView<'_>,
    status: &str,
    mouse: Option<(i32, i32)>,
) -> u32 {
    let palette = &menu.palette;
    let mut painted = draw_background(frame, menu, OPTIONS_BACKGROUND);

    // Panel titles (indices 0..6); the mode selects which panels are drawn.
    draw_panel_title(frame, palette, &CONFIG_ITEMS[0]);
    if view.show_opponent {
        draw_panel_title(frame, palette, &CONFIG_ITEMS[1]);
    }
    draw_panel_title(frame, palette, &CONFIG_ITEMS[2]);
    draw_panel_title(frame, palette, &CONFIG_ITEMS[3]);
    if view.show_economy {
        for item in CONFIG_ITEMS.iter().take(7).skip(4) {
            draw_panel_title(frame, palette, item);
        }
    }

    // AI difficulty: values + description.
    if view.show_opponent {
        for row in 0..6 {
            let item = CONFIG_ITEMS[7 + row];
            draw_caption(frame, palette, item.rect, item.text, BROWN, true);

            if view.opponent as usize == row {
                draw_selector(frame, palette, item.rect);
            }
        }
        draw_wrapped(
            frame,
            palette,
            DIFFICULTY_DESCRIPTION,
            DIFFICULTY_DESCRIPTIONS[(view.opponent as usize).min(5)],
            YELLOW,
        );
    }

    // Timers: titles (yellow) + rows (brown) + selection.
    draw_caption(
        frame,
        palette,
        CONFIG_ITEMS[13].rect,
        CONFIG_ITEMS[13].text,
        YELLOW,
        true,
    );
    draw_caption(
        frame,
        palette,
        CONFIG_ITEMS[14].rect,
        CONFIG_ITEMS[14].text,
        YELLOW,
        true,
    );

    for index in 0..7 {
        let item = CONFIG_ITEMS[15 + index];
        draw_caption(frame, palette, item.rect, item.text, BROWN, true);
        if view.timer_index == index {
            draw_selector(frame, palette, item.rect);
        }

        let item = CONFIG_ITEMS[22 + index];
        draw_caption(frame, palette, item.rect, item.text, BROWN, true);
        if view.endturn_index == index {
            draw_selector(frame, palette, item.rect);
        }
    }

    // Game mode.
    let play_items = [CONFIG_ITEMS[29], CONFIG_ITEMS[30]];
    for (index, item) in play_items.iter().enumerate() {
        draw_caption(frame, palette, item.rect, item.text, BROWN, true);
        let selected = match view.play_mode {
            PlayMode::TurnBased => index == 0,
            PlayMode::SimultaneousMoves => index == 1,
            PlayMode::Unknown => false,
        };
        if selected {
            draw_selector(frame, palette, item.rect);
        }
    }

    if view.show_economy {
        // Starting credits.
        for index in 0..6 {
            let item = CONFIG_ITEMS[31 + index];
            draw_caption(frame, palette, item.rect, item.text, YELLOW, true);
            let item = CONFIG_ITEMS[37 + index];
            draw_caption(frame, palette, item.rect, item.text, BROWN, true);
            if view.credit_index == index {
                draw_selector(frame, palette, item.rect);
            }
        }

        // Resource levels.
        for (caption, index) in [(43usize, 0usize), (44, 1), (45, 2), (46, 3)] {
            let item = CONFIG_ITEMS[caption];
            draw_caption(frame, palette, item.rect, item.text, YELLOW, false);

            let start = [47usize, 50, 53, 56][index];
            let selected = match index {
                0 => view.raw,
                1 => view.fuel,
                2 => view.gold,
                _ => view.derelicts,
            } as usize;

            for column in 0..3 {
                let item = CONFIG_ITEMS[start + column];
                draw_caption(frame, palette, item.rect, item.text, BROWN, true);
                if selected == column {
                    draw_selector(frame, palette, item.rect);
                }
            }
        }

        // Victory condition.
        draw_caption(
            frame,
            palette,
            CONFIG_ITEMS[59].rect,
            CONFIG_ITEMS[59].text,
            YELLOW,
            true,
        );
        draw_caption(
            frame,
            palette,
            CONFIG_ITEMS[60].rect,
            CONFIG_ITEMS[60].text,
            YELLOW,
            true,
        );

        for index in 0..3 {
            let item = CONFIG_ITEMS[61 + index];
            draw_caption(frame, palette, item.rect, item.text, BROWN, true);
            if view.victory_type == VictoryType::Duration && view.duration_index == index {
                draw_selector(frame, palette, item.rect);
            }

            let item = CONFIG_ITEMS[64 + index];
            draw_caption(frame, palette, item.rect, item.text, BROWN, true);
            if view.victory_type == VictoryType::Score && view.score_index == index {
                draw_selector(frame, palette, item.rect);
            }
        }

        // Numeric limit fields: 67 — Duration, 68 — Score (Text_TypeWriter_TextBox,
        // color `GNW_TEXT_OUTLINE | 0xFF`).
        let limit = view
            .victory_text
            .map_or_else(|| view.victory_limit.to_string(), ToString::to_string);

        for (index, active) in [
            (67usize, view.victory_type == VictoryType::Duration),
            (68, view.victory_type == VictoryType::Score),
        ] {
            if !active {
                continue;
            }
            let item = CONFIG_ITEMS[index];
            draw_caption(frame, palette, item.rect, &limit, SILVER, true);
        }

        draw_caption(
            frame,
            palette,
            CONFIG_ITEMS[69].rect,
            CONFIG_ITEMS[69].text,
            YELLOW,
            true,
        );
        draw_caption(
            frame,
            palette,
            CONFIG_ITEMS[70].rect,
            CONFIG_ITEMS[70].text,
            YELLOW,
            true,
        );
    }

    // Player name field: a Rust client extension of the single-player screen, so
    // the network `Options` sub-screen (no `name`) leaves the area untouched.
    if let Some(name) = view.name {
        frame.fill_rect(NAME_FIELD, Rgba::BLACK);
        let name = if view.name_editing {
            format!("Name: {name}_")
        } else {
            format!("Name: {name}")
        };
        draw_text_gnw(
            frame,
            NAME_FIELD.ulx + 4,
            NAME_FIELD.uly + 5,
            GnwFontId::Font5.font(),
            &name,
            palette.rgba(GREEN),
        );
    }

    // Bottom row of buttons: Cancel (MNUBTN4U), ? (MNUBTN5U), Done (MNUBTN6U).
    for (rect, label, resource) in [
        (OPTIONS_CANCEL, "Cancel", 4usize),
        (OPTIONS_HELP, "?", 5),
        (OPTIONS_DONE, "Done", 6),
    ] {
        let Some(pair) = menu.mnubtn_pair(resource) else {
            continue;
        };
        let hovered = mouse.is_some_and(|(x, y)| rect.contains(x, y));
        painted += draw_image_button(
            frame,
            palette,
            pair.image(false),
            pair.image(true),
            rect,
            label,
            hovered,
        );
    }

    draw_status(frame, palette, status, PixelRect::new(16, 425, 620, 12));
    painted
}

/// The party block of the network `Options` screen.
///
/// A network party has no computer-opponent seat, so `GameConfigMenu::DrawPanels`
/// (`gameconfigmenu.cpp:328-343`) skips that panel in mode 3/4 and leaves the
/// `OPTNFRM` placeholder strip empty. The port fills the freed panel with the
/// party roster instead: one pair of lines per occupied jar — the player name in
/// yellow, then the local player's clan (the peer's clan is not part of packets
/// 30/35) and the packet-35 READY state in green (waiting — brown).
///
/// Drawn after [`draw_options`], which keeps the single-player screen 1:1.
pub(crate) fn draw_party_panel(
    frame: &mut RgbaBuffer,
    palette: &crate::panels::UiPalette,
    lines: &[(String, (u8, u8, u8))],
) -> u32 {
    let font = GnwFontId::Font5.font();
    let title = ConfigItem {
        rect: CONFIG_ITEMS[1].rect,
        text: "Network Party",
    };

    draw_panel_title(frame, palette, &title);

    let left = CONFIG_ITEMS[1].rect.ulx + 2;
    let mut y = CONFIG_ITEMS[1].rect.uly + 32;
    let mut painted = 0;

    for (text, color) in lines {
        if y + font.height() > 222 {
            break;
        }
        let text = truncate_to_width(text, CONFIG_ITEMS[1].rect.width - 4, font);

        painted += u32::try_from(draw_text_gnw_shadowed(
            frame,
            left,
            y,
            font,
            &text,
            palette.rgba(color.0),
            palette.rgba(color.1),
            palette.rgba(color.2),
        ))
        .unwrap_or(0);
        y += font.height() + 3;
    }

    painted
}

/// `PlanetSelectMenu` screen (1:1): 3×2 minimaps, arrows, name and description.
pub(crate) fn draw_planet(
    frame: &mut RgbaBuffer,
    menu: &MenuAssets,
    form: &GameSetupForm,
    status: &str,
    mouse: Option<(i32, i32)>,
) -> u32 {
    let palette = &menu.palette;
    let mut painted = draw_background(frame, menu, "PLANETSE");
    let font = GnwFontId::Font5.font();

    // Screen title and the selected planet name.
    draw_text_gnw_centered(
        frame,
        PLANET_TITLE,
        font,
        "Planet Select Menu",
        palette.rgba(GREEN),
    );
    draw_text_gnw_centered(
        frame,
        PLANET_NAME,
        font,
        PLANET_NAMES[form.world()],
        palette.rgba(GREEN),
    );

    // Big planet picture (SNOW_PIC + world/6, origin 26,98).
    if let Some(Some(picture)) = menu.planet_group_pictures.get(form.world() / 6) {
        painted += draw_big_image_at(frame, picture, palette, PLANET_PICTURE);
    }

    // Six slots: minimaps of the current group's planets.
    let first = form.world_group_first();
    for (slot, rect) in PLANET_SLOTS.iter().enumerate() {
        let world = first + slot;

        if world < PLANET_NAMES.len() {
            if let Some(image) = form.minimaps.get(world).and_then(|entry| entry.as_ref()) {
                painted += blit_minimap(frame, *rect, image);
            } else {
                // No `.WRL` — an honest placeholder instead of a minimap.
                frame.fill_rect(*rect, palette.rgba(0x14));
                draw_text_gnw_centered(
                    frame,
                    PixelRect::new(rect.ulx, rect.uly + 48, rect.width, 16),
                    font,
                    "no map data",
                    palette.rgba(TEXT),
                );
            }
        }

        if world == form.world() {
            // `DrawTexts`: a red 2-pixel frame around the selected slot.
            draw_box(frame, *rect, Rgba::rgb(252, 0, 0), 2);
        }
    }

    // Group arrows.
    if let Some((left, right)) = menu.planet_arrows.as_ref() {
        painted += blit_simple(
            frame,
            palette,
            left,
            PLANET_ARROW_LEFT.ulx,
            PLANET_ARROW_LEFT.uly,
            true,
        );
        painted += blit_simple(
            frame,
            palette,
            right,
            PLANET_ARROW_RIGHT.ulx,
            PLANET_ARROW_RIGHT.uly,
            true,
        );
    }

    // Planet description: multiline text, green.
    let description = PLANET_DESCRIPTIONS[form.world()];
    let mut y = PLANET_DESCRIPTION.uly + 2;

    for line in wrap_text(description, PLANET_DESCRIPTION.width) {
        if y + font.height() > PLANET_DESCRIPTION.uly + PLANET_DESCRIPTION.height {
            break;
        }
        draw_text_gnw(
            frame,
            PLANET_DESCRIPTION.ulx,
            y,
            font,
            &line,
            palette.rgba(GREEN),
        );
        y += font.height() + 1;
    }

    // Random/Cancel/?/Done buttons.
    for (rect, label, resource) in PLANET_BUTTONS {
        let Some(pair) = menu.mnubtn_pair(resource) else {
            continue;
        };
        let hovered = mouse.is_some_and(|(x, y)| rect.contains(x, y));
        painted += draw_image_button(
            frame,
            palette,
            pair.image(false),
            pair.image(true),
            rect,
            label,
            hovered,
        );
    }

    draw_status(frame, palette, status, PixelRect::new(41, 414, 400, 12));
    painted
}

/// `ChoosePlayerMenu` screen (1:1): 4 teams × 3 types + team flags.
pub(crate) fn draw_players(
    frame: &mut RgbaBuffer,
    menu: &MenuAssets,
    form: &GameSetupForm,
    status: &str,
    mouse: Option<(i32, i32)>,
) -> u32 {
    let palette = &menu.palette;
    let mut painted = draw_background(frame, menu, PLAYERS_BACKGROUND);
    let font = GnwFontId::Font5.font();

    draw_text_gnw_centered(
        frame,
        PLAYERS_TITLE,
        font,
        form.players_title(),
        palette.rgba(GREEN),
    );

    for (rect, label) in PLAYER_HEADERS {
        draw_text_gnw_centered(frame, rect, font, label, palette.rgba(GREEN));
    }

    for row in 0..LOCAL_TEAM_COUNT {
        let kind = form.setup.team_types[row];

        for column in 0..3 {
            let rect = player_type_button_rect(row, column);
            let selected = match column {
                0 => kind == TeamKind::Player,
                1 => kind == TeamKind::Computer,
                _ => kind == TeamKind::None,
            };
            let Some(pair) = menu.team_kind_buttons[column].as_ref() else {
                continue;
            };
            let image = if selected {
                pair.image(true)
            } else {
                pair.image(false)
            };
            painted += blit_simple(frame, palette, image, rect.ulx, rect.uly, true);
        }

        // Team flag (`CH_TM1_U`…): a click — clan selection.
        let rect = player_banner_rect(row);
        if let Some(pair) = menu.team_banners[row].as_ref() {
            painted += blit_simple(frame, palette, pair.image(false), rect.ulx, rect.uly, true);
        }

        // Emblem of the selected clan on the team flag: C++ `Copy(clan_logo_id,
        // 41, 40)` (`CLN0LOGO + clan`). The point (41,40) is the picture anchor, so
        // its own `ulx/uly` are subtracted (`WindowManager_DecodeSimpleImage`).
        let clan_index = form.setup.team_clans[row] as usize;
        let logo = menu
            .clan_logos
            .get(clan_index)
            .and_then(Option::as_ref)
            .or(menu.clan_logo.as_ref());
        if let Some(logo) = logo {
            painted +=
                blit_simple_anchored(frame, palette, logo, rect.ulx + 41, rect.uly + 40, true);
        }

        // M-AI (F1): the driver of the slot is port-only state — the badge under the
        // slot's `Computer` button shows it without `--debug-text`
        // (`ai-plugin-design.md` §6.3). The right click cycles
        // `builtin` → `plugin` → `bt-tree` → `llm.*`, so the owner sees the result
        // immediately; an external label uses the wider strip so the cycle-6 profile
        // (`bt-tree combined_arms`) fits.
        if let Some(badge) = form.driver_badge(row) {
            let badge_rect = player_driver_label_rect(row, badge.external);
            let base = if badge.external {
                palette.rgba(YELLOW.0)
            } else {
                palette.rgba(GREEN)
            };

            // A model name may be wider than the strip: the badge is chrome,
            // so it is clipped to its own width instead of spilling over the screen.
            let label = truncate_to_width(&badge.label, badge_rect.width, font);

            painted += draw_text_gnw_centered_shadowed(
                frame,
                badge_rect,
                font,
                &label,
                base,
                Rgba::rgb(0, 0, 0),
                Rgba::rgb(0, 0, 0),
            ) as u32;
        }
    }

    for (rect, label, resource) in PLAYER_BUTTONS {
        let Some(pair) = menu.mnubtn_pair(resource) else {
            continue;
        };
        let hovered = mouse.is_some_and(|(x, y)| rect.contains(x, y));
        painted += draw_image_button(
            frame,
            palette,
            pair.image(false),
            pair.image(true),
            rect,
            label,
            hovered,
        );
    }

    // M-AI (F1): the driver choice of the computer slots is surfaced here. The line
    // goes through `draw_status`, i.e. it is chrome that appears only with
    // `--debug-text`/`MAXBRH_DEBUG_TEXT`; the `CHOSPLYR` screen itself keeps its three
    // original buttons and its golden frame is unchanged (`ai-plugin-design.md` §6.3).
    let driver_line = form.driver_status_line();
    let status = match (status.is_empty(), driver_line.is_empty()) {
        (_, true) => status.to_string(),
        (true, false) => driver_line,
        (false, false) => format!("{status} | {driver_line}"),
    };

    draw_status(frame, palette, &status, PixelRect::new(16, 424, 330, 12));
    painted
}

/// `ClanSelectMenu` screen (`clanselectmenu.cpp`): 8 clans, logos on
/// the cards, names, Random/Cancel/?/Done, and under the cards the description
/// of the selected clan's bonuses (`ClanSelectMenu::DrawClanUpgrades`).
///
/// `clan_team` — the setup team the pick belongs to (`Some`, the `Team: clan`
/// line is drawn above the description); `None` for the Multiplayer Setup Menu,
/// where the oracle's `menu_clan_select_menu_loop(0)` shows the description at
/// the top of the text area without a team line.
///
/// The description comes from `SC_CLANS` (`ClanSelectMenu::DrawClanUpgrades`,
/// `clanselectmenu.cpp:165-220`): the archetype line in green, then the unit
/// bonus list (`{unit}: {+N attribute}, …`) in the dim `0xA2` color. The
/// mechanics themselves (selection + application to `team_clans`) affect the
/// starting unit attributes.
pub(crate) fn draw_clan(
    frame: &mut RgbaBuffer,
    menu: &MenuAssets,
    clan_selection: max_core::enums::TeamClan,
    clan_team: Option<usize>,
    status: &str,
    mouse: Option<(i32, i32)>,
) -> u32 {
    let palette = &menu.palette;
    let mut painted = match menu.clansel.as_ref() {
        Some(background) => draw_big_image(frame, background),
        None => draw_background(frame, menu, PLAYERS_BACKGROUND),
    };
    let font = GnwFontId::Font5.font();

    draw_text_gnw_centered(
        frame,
        CLAN_TITLE,
        font,
        "Clan Selection",
        palette.rgba(GREEN),
    );

    for index in 0..CLAN_NAMES.len() {
        let rect = CLAN_SLOTS[index];
        let selected = clan_selection as usize == index + 1;

        if let Some(pair) = menu.clan_buttons[index].as_ref() {
            painted += blit_simple(
                frame,
                palette,
                pair.image(selected),
                rect.ulx,
                rect.uly,
                true,
            );
        }
        if let Some(logo) = menu.clan_logos[index + 1].as_ref() {
            // `ClanSelectMenu::ButtonInit`: `Copy(CLN1LOGO + index, 41, 40)` —
            // anchor (41,40) inside the 91×86 card.
            painted +=
                blit_simple_anchored(frame, palette, logo, rect.ulx + 41, rect.uly + 40, true);
        }

        // C++ never draws hover feedback on a clan card: the button is registered
        // with a `nullptr` hover image (`button.cpp:357`) and the selection is
        // only the pressed sprite (`clanselectmenu.cpp:71-73`). No frame here.

        let color = if selected { GREEN } else { TEXT };
        draw_text_gnw_centered(
            frame,
            CLAN_NAME_RECTS[index],
            font,
            CLAN_NAMES[index],
            palette.rgba(color),
        );
    }

    // The `ChoosePlayerMenu` context names the team above the description; the
    // `NetworkMenu` call passes `None`, as the oracle shows no team line there.
    let mut text_top = CLAN_TEXT_TOP;

    if let Some(team) = clan_team {
        let team = team.min(LOCAL_TEAM_COUNT - 1);
        let line = format!(
            "{}: {}",
            crate::hotseat::team_display_name(max_core::team::TeamId(team as u8)),
            clan_name(clan_selection)
        );

        draw_text_gnw_shadowed(
            frame,
            CLAN_TEXT_X,
            text_top,
            font,
            &line,
            palette.rgba(GREEN),
            palette.rgba(0xA7),
            palette.rgba(0xE6),
        );
        text_top += CLAN_TEXT_LINE;
    }

    // `DrawClanUpgrades`: the archetype description (`GetDescription`) in green
    // and, one line below, the per-unit bonus table (`GetUnitTradeoff`)
    // in the dim `0xA2` color of the oracle call.
    draw_text_gnw_shadowed(
        frame,
        CLAN_TEXT_X,
        text_top + 2,
        font,
        clan_description(clan_selection),
        palette.rgba(GREEN),
        palette.rgba(0xA7),
        palette.rgba(0xE6),
    );

    let bonuses = clan_bonus_text(clan_selection);

    if !bonuses.is_empty() {
        let bonus_top = text_top + CLAN_TEXT_LINE + 4;

        for (index, text) in wrap_gnw_text(&bonuses, CLAN_TEXT_WIDTH)
            .iter()
            .take(CLAN_BONUS_LINES)
            .enumerate()
        {
            draw_text_gnw_shadowed(
                frame,
                CLAN_TEXT_X,
                bonus_top + index as i32 * CLAN_TEXT_LINE,
                font,
                text,
                palette.rgba(0xA2),
                palette.rgba(0xA7),
                palette.rgba(0xE6),
            );
        }
    }

    for (rect, label, resource) in CLAN_BUTTONS {
        let Some(pair) = menu.mnubtn_pair(resource) else {
            continue;
        };
        let hovered = mouse.is_some_and(|(x, y)| rect.contains(x, y));
        painted += draw_image_button(
            frame,
            palette,
            pair.image(false),
            pair.image(true),
            rect,
            label,
            hovered,
        );
    }

    draw_status(frame, palette, status, PixelRect::new(16, 424, 560, 12));
    painted
}
