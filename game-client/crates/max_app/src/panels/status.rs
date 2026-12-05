//! Status messages: text, styles and the 1:1/HD message boxes.
//!
//! Split from `panels` under HR-2.2; behaviour-neutral.

use super::*;

/// Statistics row label — `_(id)` from `game_manager.cpp` (`language.json`).
///
/// C++ identifiers → en-US strings: `c02c` Hits, `5027` Ammo, `1274` Cargo,
/// `c372` Speed, `2bce` Shots, `8d59`/`3aea`/`81c5`/`160c` Usage, `848e` Power,
/// `1e1a` Teams, `d28b`/`c9b3`/`d4ca`/`7be8`/`5f25` Total, `c54a` points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatLabel {
    /// Row 1 — `_(c02c)`.
    Hits,
    /// Row 2 for armed units — `_(5027)`.
    Ammo,
    /// Row 2 for storages/transport — `_(1274)`; raw-material storage,
    /// icon `SI_RAW`.
    Cargo,
    /// Row 2 for a fuel storage — `_(1274)`, icon `SI_FUEL`.
    CargoFuel,
    /// Row 2 for a gold storage — `_(1274)`, icon `SI_GOLD`.
    CargoGold,
    /// Row 3 for mobile units — `_(c372)`.
    Speed,
    /// Row 4 — `_(2bce)`.
    Shots,
    /// `DrawInfoDisplayType1/2` — `_(8d59)`/`_(3aea)`/`_(81c5)`/`_(160c)`.
    Usage,
    /// `DrawInfoDisplayType2` for a generator — `_(848e)`.
    Power,
    /// `DrawInfoDisplayType1` for a worker generator — `_(1e1a)`.
    Teams,
    /// `DrawInfoDisplayType1/2/3` and the complex stock — `_(d28b)`/`_(c9b3)`/
    /// `_(d4ca)`/`_(7be8)`/`_(5f25)`.
    Total,
    /// `DrawInfoDisplayType3` (greenhouse) — `_(c54a)`.
    Points,
}

impl StatLabel {
    /// Row label (the `en-US` value from `language.json` — as in the game).
    pub const fn caption(self) -> &'static str {
        match self {
            Self::Hits => "Hits",
            Self::Ammo => "Ammo",
            Self::Cargo | Self::CargoFuel | Self::CargoGold => "Cargo",
            Self::Speed => "Speed",
            Self::Shots => "Shots",
            Self::Usage => "Usage",
            Self::Power => "Power",
            Self::Teams => "Teams",
            Self::Total => "Total",
            Self::Points => "points",
        }
    }
}

/// Icon family of a statistics row — the `SI_*`/`EI_*` pair repeated after the label
/// (`GameManager_DrawInfoDisplayRowIcons`, `game_manager.cpp:7290`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatIcon {
    /// `SI_HITSB`; red/yellow variants are chosen by the row colour.
    Hits,
    /// `SI_AMMO`.
    Ammo,
    /// `SI_RAW`.
    Raw,
    /// `SI_FUEL`.
    Fuel,
    /// `SI_GOLD`.
    Gold,
    /// `SI_LAND` — land transport cargo (`CARGO_TYPE_LAND`).
    Land,
    /// `SI_SEA` — sea transport cargo (`CARGO_TYPE_SEA`).
    Sea,
    /// `SI_AIR` — air transport cargo (`CARGO_TYPE_AIR`).
    Air,
    /// `SI_SPEED`.
    Speed,
    /// `SI_SHOTS`.
    Shots,
    /// `SI_POWER` (`DrawInfoDisplayType2`).
    Power,
    /// `SI_WORK` (`DrawInfoDisplayType1/3`).
    Work,
}

impl StatIcon {
    /// `(full, empty)` resource names — C++ `icon` / `icon + 1`
    /// (`resourcetable.hpp:658-687`).
    pub(crate) const fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Hits => ("SI_HITSB", "EI_HITSB"),
            Self::Ammo => ("SI_AMMO", "EI_AMMO"),
            Self::Raw => ("SI_RAW", "EI_RAW"),
            Self::Fuel => ("SI_FUEL", "EI_FUEL"),
            Self::Gold => ("SI_GOLD", "EI_GOLD"),
            Self::Land => ("SI_LAND", "EI_LAND"),
            Self::Sea => ("SI_SEA", "EI_SEA"),
            Self::Air => ("SI_AIR", "EI_AIR"),
            Self::Speed => ("SI_SPEED", "EI_SPEED"),
            Self::Shots => ("SI_SHOTS", "EI_SHOTS"),
            Self::Power => ("SI_POWER", "EI_POWER"),
            Self::Work => ("SI_WORK", "EI_WORK"),
        }
    }
}

/// One drawn statistics row (`GameManager_DrawInfoDisplayRow`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatRow {
    /// Label (the left box 45…75 px).
    pub label: StatLabel,
    /// Pips after the label (75 px onwards) — `icon` of the C++ call.
    pub icon: StatIcon,
    /// Current value (`current_value` after `std::min(current, base)`).
    pub current: i32,
    /// Base (`base_value`); the row is drawn only if `base != 0`.
    pub base: i32,
    /// Step of the C++ pips icons (`factor`); `0` — C++ does not draw the row at all.
    pub factor: i32,
}

impl StatRow {
    /// Value text: `sprintf(text, "%i/%i", current_value, base_value)`.
    pub fn text(&self) -> String {
        format!("{}/{}", self.current, self.base)
    }

    /// Value color — `GameManager_DrawInfoDisplayRow`:
    /// red `≤ base/4`, yellow `≤ base/2`, otherwise green.
    pub fn color(&self) -> u8 {
        if self.base <= 0 {
            return TEXT;
        }
        if self.current <= self.base / 4 {
            RED
        } else if self.current <= self.base / 2 {
            YELLOW
        } else {
            GREEN
        }
    }
}

/// The "Enemy %s in radar range." notice — `GameManager_NotifyEvent(unit, 0)`
/// (`game_manager.cpp:3458-3462`), called from `UnitInfo::SpotByTeam` →
/// `RadarPing` (`unitinfo.cpp:2810-2839/3711-3717`) when the **player's** team
/// spots an enemy. `%s` is `GetSingularName()` → [`crate::buildmenu::unit_name`].
///
/// Shown as `MESSAGE_BOX_NOTICE` (`MessageManager_DrawMessage`) and repeated in
/// the log (the turn report of `game_manager.cpp:8180` also goes there).
pub fn enemy_spotted_message(unit_type: UnitType) -> String {
    format!(
        "Enemy {} in radar range.",
        crate::buildmenu::unit_name(unit_type)
    )
}

/// `GameManager_GetUnitStatusMessage` (`game_manager.cpp:7610-7649`) — the status
/// line of the selected unit in the corner portrait (`WINDOW_CORNER_FLIC`).
///
/// `GameManager_UpdateInfoDisplay` (`:7677-7678`) prints it one text line under
/// the display name (`GNW_TEXT_FONT_2`, color `0xA2`, width 128).
///
/// `player_team` is C++ `GameManager_PlayerTeam`: the auto-survey/`Manual`/
/// mine-laying overrides apply to the player's own `ORDER_AWAIT`/`ORDER_MOVE`
/// units only (`:7628-7645`, the last applicable override wins), while
/// `ORDER_DISABLE` shows the remaining turns for every team except the aliens
/// (`:7617-7623`).
pub fn unit_status_message(unit: &UnitInfo, player_team: TeamId) -> String {
    if unit.orders == UnitOrder::Disable && unit.team != TeamId::ALIEN {
        return if unit.disabled_turns_remaining == 1 {
            "Disabled 1 turn.".to_string()
        } else {
            format!("Disabled {} turns.", unit.disabled_turns_remaining)
        };
    }

    if matches!(unit.orders, UnitOrder::Await | UnitOrder::Move) && unit.team == player_team {
        // The oracle's order of `if`s, so a later override wins: laying a mine
        // (`laying_state` 2/1) is shown over `Manual`, which is shown over
        // auto-survey (`:7630-7644`).
        if unit.laying_state == 1 {
            return "Removing mines".to_string();
        }

        if unit.laying_state == 2 {
            return "Placing mines".to_string();
        }

        if unit.disabled_reaction_fire {
            return "Reaction Fire Off".to_string();
        }

        if unit.auto_survey {
            return "Surveying".to_string();
        }
    }

    ORDER_STATUS_MESSAGES[unit.orders as usize].to_string()
}

/// Selected unit hint text — `GameManager_DrawUnitStatusMessage` +
/// `GameManager_DrawBuilderUnitStatusMessage` (`game_manager.cpp:7893/8038`).
///
/// Returns `None` if there is no hint for the unit (C++ draws the message
/// only for `ORDER_BUILD`/`CLEAR`/`HALT_BUILDING`/`HALT_BUILDING_2`).
pub fn builder_status_message(state: StateRef<'_>, unit: &UnitInfo) -> Option<String> {
    if !matches!(
        unit.orders,
        UnitOrder::Build | UnitOrder::Clear | UnitOrder::HaltBuilding | UnitOrder::HaltBuilding2
    ) {
        return None;
    }

    if unit.unit_type == UnitType::Bulldozer {
        return Some(format!(
            "Number of turns to clear site: {}.",
            unit.build_time
        ));
    }

    if unit.state == UnitOrderState::UnitReady {
        let building = unit
            .parent_unit
            .and_then(|id| state.unit(id))
            .map(|building| crate::buildmenu::unit_name(building.unit_type))
            .unwrap_or_default();
        let builder = crate::buildmenu::unit_name(unit.unit_type);

        return Some(if !unit.is_mobile() {
            FINISHED_FACTORY
                .replace("{building}", building)
                .replace("{builder}", builder)
        } else {
            FINISHED_CONSTRUCTION
                .replace("{building}", building)
                .replace("{builder}", builder)
        });
    }

    let &unit_type = unit.build_list.first()?;
    let name = crate::buildmenu::unit_name(unit_type);
    let build_rate = i32::from(unit.build_rate.max(1));

    if matches!(
        unit.orders,
        UnitOrder::HaltBuilding | UnitOrder::HaltBuilding2
    ) {
        return Some(format!(
            "Was building {name}, with {} turns to completion.",
            unit.build_time
        ));
    }

    let (turns, _) = state.turns_and_consumption(unit, unit_type, build_rate);

    Some(format!(
        "Currently building: {name}.\nTurns to completion: {turns}."
    ))
}

/// `MessageBoxStyle` (`message_manager.hpp:37`, `MESSAGE_BOX_STYLE_COUNT`):
/// which background colour table the message box uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MessageBoxStyle {
    /// `MESSAGE_BOX_INFO` — `ResourceManager_DarkeningColorIndexTable`.
    #[default]
    Info,
    /// `MESSAGE_BOX_NOTICE` — `Color_GenerateIntensityTable2`
    /// (`message_manager.cpp:92`): neutral grey, red on the snow tilesets.
    Notice,
    /// `MESSAGE_BOX_WARNING` — `Color_GenerateIntensityTable3`
    /// (`message_manager.cpp:88`): red, the tileset only changes the factor.
    Warning,
}

/// `MessageManager_DrawMessage` + `MessageManager_DrawMessageBox`
/// (`message_manager.cpp:144/206`).
///
/// Background — the style table (`MessageManager_MessageBox_BgColorArray`,
/// `message_manager.cpp:50-54`): `INFO` darkens, `NOTICE`/`WARNING` tint the pixels
/// under the box (the box is transparent over the map, not an opaque fill). Text —
/// `Font5` in `0xFF` with `GNW_TEXT_OUTLINE` (`MessageManager_DrawMessageBoxText`,
/// `message_manager.cpp:98-122`): a black copy shifted by one pixel and the white
/// fill on top. Rectangle: `(area.ulx, area.uly + 10)`, width = the longest line + 20,
/// height = `20 + 10 * lines`.
///
/// `snow` — the tileset is one of `SNOW_1..SNOW_6` (`World::
/// GetMessageBoxNoticeTintParameters`/`GetMessageBoxWarningTintParameters`,
/// `world.cpp:1003-1026`).
pub fn draw_status_message(
    frame: &mut RgbaBuffer,
    area: PixelRect,
    palette: &UiPalette,
    text: &str,
    style: MessageBoxStyle,
    snow: bool,
) -> u32 {
    if text.is_empty() || area.width <= 0 {
        return 0;
    }

    let font = GnwFontId::Font5.font();
    // `MessageManager_WrapText(text, width - 20)`: lines wrap by words.
    let max_line = (area.width - 20).max(20);
    let mut lines: Vec<String> = Vec::new();

    for line in text.split('\n') {
        let mut current = String::new();

        for word in line.split(' ') {
            let candidate = if current.is_empty() {
                word.to_string()
            } else {
                format!("{current} {word}")
            };

            if font.text_width(&candidate) > max_line && !current.is_empty() {
                lines.push(std::mem::take(&mut current));
                current.push_str(word);
            } else {
                current = candidate;
            }
        }

        lines.push(current);
    }

    let width = (lines
        .iter()
        .map(|line| font.text_width(line))
        .max()
        .unwrap_or(0)
        + 20)
        .min(area.width);
    let height = 20 + 10 * lines.len() as i32;
    let rect = PixelRect::new(area.ulx, area.uly + 10, width, height);
    let mut painted = 0;

    let mut cache: std::collections::HashMap<[u8; 3], Rgba> = std::collections::HashMap::new();

    for y in rect.uly..rect.lry() {
        for x in rect.ulx..rect.lrx() {
            let Some(color) = frame.get(x, y) else {
                continue;
            };
            let key = [color.r, color.g, color.b];
            let mapped = match cache.get(&key) {
                Some(mapped) => *mapped,
                None => {
                    let mapped = palette.message_box_color(style, snow, color);
                    cache.insert(key, mapped);
                    mapped
                }
            };

            if frame.set(x, y, mapped) {
                painted += 1;
            }
        }
    }

    for (index, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }

        // `MessageManager_DrawMessageBoxText`: `Text_Blit` with `GNW_TEXT_OUTLINE`
        // (`color = 0xFF`): the black copy at (+1, +1) first, the white fill on top.
        let drawn = draw_text_gnw_outlined(
            frame,
            rect.ulx + 10,
            rect.uly + 10 + 10 * index as i32,
            font,
            line,
            palette.rgba(0xFF),
            palette.rgba(0),
        );

        painted += drawn.max(0) as u32;
    }
    painted
}

/// The HD twin of [`draw_status_message`] (`remaster-hd.md` §R6/§R7).
///
/// The same message box, laid out and drawn at the render scale: `S` multiplies
/// every logical metric (the `-20` of the wrap width, the `+20`/`+10` box
/// margins, the `10` per line and the `Text_TextLine` outline shift), and the
/// glyphs come from the HD `Font5` atlas ([`max_render::hd_text`]). With an HD
/// atlas that is the exact `×S` upscale of the original bitmap the result is
/// byte-identical to the `×S` upscale of the 1:1 box (the R6 golden invariant).
///
/// The background is the same colour table applied to the already drawn pixels
/// (`MessageManager_MessageBox_BgColorArray`), exactly like the 1:1 function:
/// the box is transparent over the map, not an opaque fill.
///
/// Anti-aliasing is not a parameter here (`gpu-aa-design.md`): the box is laid
/// out at `S` only and the output layer smooths the finished frame.
#[allow(clippy::too_many_arguments)]
pub fn draw_status_message_hd(
    frame: &mut RgbaBuffer,
    area: PixelRect,
    palette: &UiPalette,
    text: &str,
    style: MessageBoxStyle,
    snow: bool,
    font: &max_render::hd_text::HdFontAtlas,
) -> u32 {
    if text.is_empty() || area.width <= 0 {
        return 0;
    }

    let factor = font.scale().scale().max(1) as i32;
    // `MessageManager_WrapText(text, width - 20)` at `×S`.
    let max_line = (area.width - 20 * factor).max(20 * factor);
    let mut lines: Vec<String> = Vec::new();

    for line in text.split('\n') {
        let mut current = String::new();

        for word in line.split(' ') {
            let candidate = if current.is_empty() {
                word.to_string()
            } else {
                format!("{current} {word}")
            };

            if font.text_width(&candidate) > max_line && !current.is_empty() {
                lines.push(std::mem::take(&mut current));
                current.push_str(word);
            } else {
                current = candidate;
            }
        }

        lines.push(current);
    }

    let width = (lines
        .iter()
        .map(|line| font.text_width(line))
        .max()
        .unwrap_or(0)
        + 20 * factor)
        .min(area.width);
    let height = 20 * factor + 10 * factor * lines.len() as i32;
    let rect = PixelRect::new(area.ulx, area.uly + 10 * factor, width, height);
    let mut painted = 0;

    let mut cache: std::collections::HashMap<[u8; 3], Rgba> = std::collections::HashMap::new();

    for y in rect.uly..rect.lry() {
        for x in rect.ulx..rect.lrx() {
            let Some(color) = frame.get(x, y) else {
                continue;
            };
            let key = [color.r, color.g, color.b];
            let mapped = match cache.get(&key) {
                Some(mapped) => *mapped,
                None => {
                    let mapped = palette.message_box_color(style, snow, color);
                    cache.insert(key, mapped);
                    mapped
                }
            };

            if frame.set(x, y, mapped) {
                painted += 1;
            }
        }
    }

    for (index, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }

        // `MessageManager_DrawMessageBoxText`: the black copy at `+S, +S`
        // first, the white fill on top.
        let drawn = max_render::hd_text::draw_text_hd_outlined(
            frame,
            rect.ulx + 10 * factor,
            rect.uly + 10 * factor + 10 * factor * index as i32,
            font,
            line,
            palette.rgba(0xFF),
            palette.rgba(0),
        );

        painted += drawn.max(0) as u32;
    }

    painted
}
