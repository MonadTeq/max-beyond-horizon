//! Victory/defeat screen — a port of `menu_draw_game_over_screen` (`menu.cpp:165`).
//!
//! 1:1 layout:
//! * background — one of `ENDGAME1`…`ENDGAME9` (`menu_briefing_backgrounds`);
//! * the **Game Over** title (`_(71f1)`) at (100,10), width 440, silver;
//! * team columns: `ulx` starts at 80 and grows by 110; the team number
//!   (1…4) at (ulx,44), the team name (`*_team_name`) at (ulx,61) with height 55;
//! * statistics rows: `Points` (116), `Factories Built` (166),
//!   `Mines Built` (198), `Buildings Built` (230), `Lost` buildings (246),
//!   `Units Built` (278), `Lost` mobile (294), `Upgrades` (326);
//! * places (`1st place`…`Eliminated`) — in the points row, for a generic game;
//! * `ENDARM` at (273, 480−22) and the `ENDOK` button at (293, 458) labelled **OK**.
//!
//! The numbers come from `GameState::teams` (`TeamInfo.team_points`,
//! `stats_*`, `casualties`), the places — from `WinLossStatus.team_rank`, which
//! is computed when the round is closed ([`crate::local::LocalOutcome`]).

use max_core::enums::{WinLossState, UNIT_END};
use max_core::team::{TeamId, TeamKind};
use max_core::universe::StateRef;
use max_core::victory::WinLossStatus;
// Explicit import of the classification extension type (`UnitTypeClassify` — sealed in
// max_core); no glob re-exports (phase 5.2).
use max_core::UnitTypeClassify;
use max_render::buffer::{PixelRect, Rgba, RgbaBuffer};
use max_render::text::{draw_text_gnw_shadowed, GnwFontId};

use crate::local::{team_name, LocalGame, LOCAL_TEAM_COUNT};
use crate::menu::{blit_simple, draw_big_image, MenuAssets};

/// Text color `Fonts_BrightSilverColor` (`fonts.cpp`).
pub const SILVER: (u8, u8, u8) = (162, 172, 199);
/// Team number colors: `team_fonts[]` (`menu.cpp:169`).
pub const TEAM_FONTS: [(u8, u8, u8); LOCAL_TEAM_COUNT] = [
    (165, 230, 199),
    (165, 238, 199),
    (165, 245, 199),
    (165, 214, 199),
];

/// Place texts (`menu_game_over_screen_places`).
pub const PLACES: [&str; 5] = [
    "Eliminated",
    "1st place",
    "2nd place",
    "3rd place",
    "4th place",
];

/// `ENDGAME1..9` backgrounds (`menu_briefing_backgrounds`).
pub const BACKGROUND_COUNT: usize = 9;

/// Screen title.
pub const TITLE_RECT: PixelRect = PixelRect::new(100, 10, 440, 16);
/// Verdict row under the title (the oracle has no such row: the table shows the
/// place only; the port states Victory/Defeat of the local team explicitly).
pub const VERDICT_RECT: PixelRect = PixelRect::new(100, 28, 440, 14);
/// Verdict fill/shadow/outline colors (`FontColor`).
pub const VICTORY_COLOR: (u8, u8, u8) = (0x02, 0xA7, 0xE6);
/// See [`VICTORY_COLOR`].
pub const DEFEAT_COLOR: (u8, u8, u8) = (0x01, 0x00, 0xE6);

/// Statistics rows: (label, y).
pub const ROWS: [(&str, i32); 7] = [
    ("Points", 116),
    ("Factories Built", 166),
    ("Mines Built", 198),
    ("Buildings Built", 230),
    ("Lost", 246),
    ("Units Built", 278),
    ("Lost", 294),
];
/// The `Upgrades` row (drawn separately — text with the credits amount).
pub const UPGRADES_ROW_Y: i32 = 326;
/// Width of the label column on the left.
pub const LABEL_WIDTH: i32 = 172;
/// OK button — `ENDOK`, (293,458).
pub const OK_RECT: PixelRect = PixelRect::new(293, 458, 72, 19);
/// `ENDARM` — (273, 480−22).
pub const ARM_POSITION: (i32, i32) = (273, 458);

/// Team name for the screen: for a human — the name from the settings, for the AI — `*_team_name`.
///
/// In hot-seat the player name is the same for everyone, so all teams there are `Red Team`,
/// `Green Team`, … (`menu.cpp:1941`: `player_name` is substituted only in
/// a single game). Renaming in game (`OptionsMenu` `PREFSPIC`) is stored in
/// [`crate::local::LocalGame::team_names`], so the name is taken from the game
/// rather than from the static settings.
pub fn display_name(local: &LocalGame, team: TeamId) -> String {
    local.display_name(team)
}

/// `ENDGAME1..9` background index.
///
/// C++: `Randomizer_Generate(9)`. The global RNG must not be touched (it is part of
/// the simulation and the CRC), so the background is chosen deterministically by turn and
/// player team — visually the same, but without affecting determinism.
pub fn background_index(local: &LocalGame) -> usize {
    let turn = local
        .outcome
        .as_ref()
        .map(|outcome| outcome.turn_counter)
        .unwrap_or(0)
        .max(0) as usize;
    let team = local
        .outcome
        .as_ref()
        .map(|outcome| outcome.team.0 as usize)
        .or_else(|| local.setup.human_team().map(|team| team.0 as usize))
        .unwrap_or(0);

    (turn + team) % BACKGROUND_COUNT
}

/// How many buildings were lost (`LOST` buildings, as in C++: `flags & BUILDING` —
/// a 2×2 footprint, i.e. [`max_core::classification::Footprint`]).
fn building_casualties(state: StateRef<'_>, team: TeamId) -> u32 {
    let info = &state.teams()[team.0 as usize];
    let mut total = 0;

    for index in 0..UNIT_END {
        let unit_type = max_core::enums::UnitType::try_from(index as u8).ok();
        let Some(unit_type) = unit_type else {
            continue;
        };

        if unit_type.is_quad() {
            total += info.casualties_for(index);
        }
    }

    total
}

/// Losses of mobile units (there is an environment flag — `MOBILE_*`).
fn mobile_casualties(state: StateRef<'_>, team: TeamId) -> u32 {
    let info = &state.teams()[team.0 as usize];
    let mut total = 0;

    for index in 0..UNIT_END {
        let unit_type = max_core::enums::UnitType::try_from(index as u8).ok();
        let Some(unit_type) = unit_type else {
            continue;
        };

        if unit_type.environment().is_some() {
            total += info.casualties_for(index);
        }
    }

    total
}

/// Data of one victory/defeat screen: the result plus what a driver knows about it.
///
/// A local match fills it from [`LocalOutcome`] ([`draw_game_over`]); a network
/// session builds it from its own final state, so both drivers paint the same
/// `menu_draw_game_over_screen` table.
pub struct ResultView<'a> {
    /// The local team (`GameManager_PlayerTeam`).
    pub team: TeamId,
    /// `WinLoss_EvaluateStatus` of the round that closed the match.
    pub status: &'a WinLossStatus,
    /// Team column names in slot order (`*_team_name`, or the player name in a
    /// single game).
    pub names: &'a [String; LOCAL_TEAM_COUNT],
    /// `ENDGAME1..9` background index.
    pub background: usize,
}

/// Whether the local team won: a scripted mission carries `Won`/`Lost`, while a
/// generic multiplayer table carries the place only (1st — a victory).
///
/// The game-over table of the oracle prints the place; the port states the
/// verdict explicitly under the title ([`VERDICT_RECT`]).
pub fn local_victory(status: &WinLossStatus, team: TeamId) -> bool {
    match status.team_status[team.0 as usize] {
        WinLossState::Won => true,
        WinLossState::Lost => false,
        _ => status.team_rank[team.0 as usize] == 1,
    }
}

/// Draws the `ENDGAME1..9` background (or the honest fallback).
pub fn draw_background(frame: &mut RgbaBuffer, menu: &MenuAssets, index: usize) -> u32 {
    if let Some(background) = menu.endgame_backgrounds.get(index) {
        draw_big_image(frame, background)
    } else if let Some(background) = menu.framepic.as_ref() {
        draw_big_image(frame, background)
    } else {
        draw_big_image(frame, &menu.mainpic)
    }
}

/// Owned game-over data of a finished match — the one input of the result screen
/// for every driver.
///
/// A local match builds it from [`LocalOutcome`](crate::local::LocalOutcome)
/// ([`local_result`]); a network session builds it from its final state and the
/// lobby roster ([`session_result`]). The screen itself is
/// [`Screen::GameOver`](crate::ui::Screen::GameOver) + [`draw_game_over`] for
/// both, so there is no parallel result renderer.
#[derive(Debug, PartialEq, Eq)]
pub struct ResultRecord {
    /// The local team (`GameManager_PlayerTeam`).
    pub team: TeamId,
    /// `WinLoss_EvaluateStatus` of the round that closed the match.
    pub status: WinLossStatus,
    /// Team column names in slot order (`*_team_name`, or the player name in a
    /// single game) — not `Copy`, so the record is cloned on read.
    pub names: [String; LOCAL_TEAM_COUNT],
    /// `ENDGAME1..9` background index.
    pub background: usize,
}

impl ResultRecord {
    /// The borrowed view `draw_result` paints.
    pub fn view(&self) -> ResultView<'_> {
        ResultView {
            team: self.team,
            status: &self.status,
            names: &self.names,
            background: self.background,
        }
    }
}

impl Clone for ResultRecord {
    fn clone(&self) -> Self {
        Self {
            team: self.team,
            status: self.status,
            names: self.names.clone(),
            background: self.background,
        }
    }
}

/// The result of a finished local match, in the shape the one screen paints.
pub fn local_result(local: &LocalGame) -> Option<ResultRecord> {
    let outcome = local.outcome.as_ref()?;
    let names: [String; LOCAL_TEAM_COUNT] =
        std::array::from_fn(|team| display_name(local, TeamId(team as u8)));

    Some(ResultRecord {
        team: outcome.team,
        status: outcome.status,
        names,
        background: background_index(local),
    })
}

/// The result of a finished network match, from the client's final state.
///
/// `names` are the lobby team names (a network party has player names); an empty
/// slot falls back to the canonical `Red Team`/`Green Team` label of the same
/// table. `turn`/`team` pick the deterministic `ENDGAME` background, exactly like
/// a local match ([`background_index`]).
pub fn session_result(
    team: TeamId,
    status: WinLossStatus,
    names: [String; LOCAL_TEAM_COUNT],
    turn: i32,
) -> ResultRecord {
    ResultRecord {
        team,
        status,
        names,
        background: (turn.max(0) as usize + usize::from(team.0)) % BACKGROUND_COUNT,
    }
}

/// The result of the local match, if any — the one accessor of the screen.
impl<D: max_core::universe::Dispatcher> crate::App<D> {
    /// The result the game-over screen paints: a network record when the session
    /// set one, otherwise the local match's own outcome.
    pub fn result_record(&self) -> Option<ResultRecord> {
        self.match_result
            .clone()
            .or_else(|| self.local.as_ref().and_then(local_result))
    }

    /// Stores the result of a finished network match (`run_client_session`), so
    /// `Screen::GameOver` paints it through the local path.
    pub fn set_match_result(&mut self, result: ResultRecord) {
        self.match_result = Some(result);
    }
}

/// Draws the victory/defeat screen from [`ResultView`].
pub fn draw_result(
    frame: &mut RgbaBuffer,
    menu: &MenuAssets,
    state: StateRef<'_>,
    view: &ResultView<'_>,
) -> u32 {
    let palette = &menu.palette;
    let font = GnwFontId::Font5.font();

    let mut painted = draw_background(frame, menu, view.background);

    let silver = |frame: &mut RgbaBuffer, x: i32, y: i32, text: &str, align: i32, width: i32| {
        let text_width = font.text_width(text);
        let x = match align {
            1 => x + (width - text_width).max(0),
            2 => x + ((width - text_width) / 2).max(0),
            _ => x,
        };
        draw_text_gnw_shadowed(
            frame,
            x,
            y,
            font,
            text,
            palette.rgba(SILVER.0),
            palette.rgba(SILVER.1),
            palette.rgba(SILVER.2),
        )
    };

    // Title `_(71f1)` = "Game Over".
    silver(
        frame,
        TITLE_RECT.ulx,
        TITLE_RECT.uly,
        "Game Over",
        0,
        TITLE_RECT.width,
    );

    // C++ passes the status of the **player's team** to `menu_draw_game_over_screen`
    // (`status.team_status[GameManager_PlayerTeam]`), not of each team.
    let player_team = view.team;
    let player_status = view.status.team_status[player_team.0 as usize];
    let generic = player_status == WinLossState::Generic;

    // Verdict of the local team: a scripted mission carries `Won`/`Lost`, a generic
    // multiplayer table carries the place (1st — a victory). The oracle prints only
    // the place; the port adds the explicit word under the title.
    let won = local_victory(view.status, player_team);
    let verdict = if won { "Victory" } else { "Defeat" };
    let verdict_color = if won { VICTORY_COLOR } else { DEFEAT_COLOR };
    let verdict_width = font.text_width(verdict);

    draw_text_gnw_shadowed(
        frame,
        VERDICT_RECT.ulx + (VERDICT_RECT.width - verdict_width).max(0) / 2,
        VERDICT_RECT.uly,
        font,
        verdict,
        palette.rgba(verdict_color.0),
        palette.rgba(verdict_color.1),
        palette.rgba(verdict_color.2),
    );

    // Team columns: only `team_type != NONE`.
    let mut ulx = 80;

    for team in 0..LOCAL_TEAM_COUNT {
        if state.teams()[team].team_type == TeamKind::None {
            continue;
        }

        ulx += 110;
        let lrx = ulx + 90;
        let team_id = TeamId(team as u8);
        let number = format!("{}", team + 1);
        let color = TEAM_FONTS[team];

        // Team number (165/230/199, 165/238/199, …).
        let number_width = font.text_width(&number);
        draw_text_gnw_shadowed(
            frame,
            ulx + ((90 - number_width) / 2).max(0),
            44,
            font,
            &number,
            palette.rgba(color.0),
            palette.rgba(color.1),
            palette.rgba(color.2),
        );

        // Team name — `Text_TextBox(..., horizontal_align = true)`.
        let name = view.names[team].as_str();
        silver(frame, ulx, 61, name, 2, lrx - ulx);

        let info = &state.teams()[team];
        let rank = view.status.team_rank[team];

        // Points, then the place (generic) or Mission Success/Failed (script).
        if generic {
            silver(frame, ulx, 116, &info.team_points.to_string(), 2, lrx - ulx);

            let place = rank.clamp(0, 4) as usize;
            silver(frame, ulx, 132, PLACES[place], 2, lrx - ulx);
        } else if team_id == TeamId::RED {
            let text = if view.status.team_status[team] == WinLossState::Won {
                "Mission Success"
            } else {
                "Mission Failed"
            };
            silver(frame, ulx, 116, text, 2, lrx - ulx);
        }

        silver(
            frame,
            ulx,
            166,
            &info.stats_factories_built.to_string(),
            2,
            lrx - ulx,
        );
        silver(
            frame,
            ulx,
            198,
            &info.stats_mines_built.to_string(),
            2,
            lrx - ulx,
        );
        silver(
            frame,
            ulx,
            230,
            &info.stats_buildings_built.to_string(),
            2,
            lrx - ulx,
        );
        silver(
            frame,
            ulx,
            246,
            &building_casualties(state, team_id).to_string(),
            2,
            lrx - ulx,
        );
        silver(
            frame,
            ulx,
            278,
            &info.stats_units_built.to_string(),
            2,
            lrx - ulx,
        );
        silver(
            frame,
            ulx,
            294,
            &mobile_casualties(state, team_id).to_string(),
            2,
            lrx - ulx,
        );

        let credits = info.stats_gold_spent_on_upgrades;
        let credits_word = if credits == 1 { "Credit" } else { "Credits" };
        silver(
            frame,
            ulx,
            UPGRADES_ROW_Y,
            &format!("{credits} {credits_word}"),
            2,
            lrx - ulx,
        );
    }

    // Row labels on the left (x=0, width 172, right-aligned).
    // «Lost» occurs twice: building losses (246) and mobile unit losses (294).
    for (label, y) in ROWS {
        silver(frame, 0, y, label, 1, LABEL_WIDTH);
    }
    silver(frame, 0, UPGRADES_ROW_Y, "Upgrades", 1, LABEL_WIDTH);

    // `ENDARM` (273, 480−22) and the `ENDOK` button (293,458) labelled "OK".
    if let Some(arm) = menu.endarm.as_ref() {
        painted += blit_simple(frame, palette, arm, ARM_POSITION.0, ARM_POSITION.1, true);
    }
    if let Some(pair) = menu.endok.as_ref() {
        painted += blit_simple(
            frame,
            palette,
            pair.image(false),
            OK_RECT.ulx,
            OK_RECT.uly,
            true,
        );
        silver(frame, OK_RECT.ulx, OK_RECT.uly + 5, "OK", 2, OK_RECT.width);
    }

    painted
}

/// Draws the victory/defeat screen of a finished match.
pub fn draw_game_over(
    frame: &mut RgbaBuffer,
    menu: &MenuAssets,
    state: StateRef<'_>,
    result: &ResultRecord,
    _mouse: Option<(i32, i32)>,
) -> u32 {
    draw_result(frame, menu, state, &result.view())
}

/// Hit on the OK button.
pub fn ok_at(x: i32, y: i32) -> bool {
    OK_RECT.contains(x, y)
}

/// Name of the winning team for the log (by ranks).
pub fn winner_line(local: &LocalGame) -> String {
    let Some(outcome) = local.outcome.as_ref() else {
        return String::new();
    };

    let winner = (0..LOCAL_TEAM_COUNT)
        .find(|team| outcome.status.team_rank[*team] == 1)
        .map(|team| team_name(TeamId(team as u8)))
        .unwrap_or("nobody");

    format!(
        "{}: {}",
        if outcome.victory { "Victory" } else { "Defeat" },
        winner
    )
}

/// Silver text color in the window palette (`Rgba` of index 162).
pub fn silver_color(palette: &crate::panels::UiPalette) -> Rgba {
    palette.rgba(SILVER.0)
}

#[cfg(test)]
#[path = "winloss_tests.rs"]
mod tests;
