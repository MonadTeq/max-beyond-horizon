//! Local match setup screen (M-SP) — 1:1 with the C++ port screens.
//!
//! Three screens, exactly in the order of `menu_custom_game_menu` (`menu.cpp:2115`):
//!
//! | # | Screen | Oracle |
//! |---|---|---|
//! | 1 | `Options` — `GameConfigMenu` (`OPTNFRM` background) | `gameconfigmenu.cpp/.hpp` |
//! | 2 | `Planet` — `PlanetSelectMenu` (`PLANETSE` background) | `planetselectmenu.cpp/.hpp` |
//! | 3 | `Players` — `ChoosePlayerMenu` (`CHOSPLYR` background) | `chooseplayermenu.cpp/.hpp` |
//!
//! The layout (coordinates, button pictures, texts) is taken from the C++ tables
//! `game_config_menu_items` / `game_config_menu_controls`,
//! `planet_select_menu_controls` and `choose_player_menu_controls`; the English
//! strings — from `assets/language.json` (`_(hash)` → `en-US`).
//!
//! # Difference from the original
//!
//! The **Name** field (player name) in C++ is set in Preferences (`PREFSPIC`), not in
//! the match setup. In the Rust client it is placed in the free space of the bottom
//! row of the `Options` screen (to the left of the `Cancel`/`?`/`Done` buttons): playing
//! locally without a name is impossible, and the Preferences screen is not ported yet. This
//! is the only addition to the original layout; the panels and buttons themselves are
//! 1:1.

use std::path::{Path, PathBuf};

use max_core::enums::{PlayMode, VictoryType};
use max_core::team::{TeamId, TeamKind};
use max_render::buffer::{PixelRect, Rgba, RgbaBuffer};
use max_render::text::{
    draw_text_gnw, draw_text_gnw_centered, draw_text_gnw_centered_shadowed, draw_text_gnw_outlined,
    draw_text_gnw_shadowed, GnwFontId,
};

use crate::assets::WORLD_ASSETS;
use crate::hotseat::{MSG_TWO_HUMANS, TITLE_HOT_SEAT, TITLE_SINGLE};
use crate::local::{LocalSetup, LOCAL_TEAM_COUNT};
use crate::menu::{
    blit_simple, blit_simple_anchored, clean_status, draw_big_image, draw_image_button,
    truncate_to_width, wrap_gnw_text, MenuAssets,
};

// The `setup` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::setup::*` paths are unchanged.
mod clan;
mod clicks;
mod draw;
mod drivers;
mod input;
mod layout;
mod options_view;
mod rows;
mod scenario;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::clan::clan_bonus_text;
pub use self::clan::clan_description;
pub use self::clan::clan_from_index;
pub use self::clan::clan_name;
pub use self::clan::hot_seat_default_teams;
pub(crate) use self::draw::blit_minimap;
pub(crate) use self::draw::draw_background;
pub(crate) use self::draw::draw_big_image_at;
pub(crate) use self::draw::draw_box;
pub(crate) use self::draw::draw_caption;
pub(crate) use self::draw::draw_panel_title;
pub(crate) use self::draw::draw_selector;
pub use self::draw::draw_setup;
pub(crate) use self::draw::draw_status;
pub(crate) use self::draw::draw_wrapped;
pub use self::draw::load_minimap;
pub(crate) use self::draw::wrap_text;
pub use self::layout::player_banner_rect;
pub use self::layout::player_driver_badge_rect;
pub use self::layout::player_driver_click_rect;
pub use self::layout::player_driver_label_rect;
pub use self::layout::player_type_button_rect;
pub(crate) use self::options_view::OptionsView;
pub(crate) use self::rows::draw_clan;
pub(crate) use self::rows::draw_options;
pub(crate) use self::rows::draw_party_panel;
pub(crate) use self::rows::draw_planet;
pub(crate) use self::rows::draw_players;

/// Text color (in the window palette) — `COLOR_GREEN`.
pub const GREEN: u8 = 0x02;
/// `TEXT` — the regular menu text color.
pub const TEXT: u8 = 0xA2;
/// `Fonts_BrightBrownColor` (`fonts.cpp`).
pub const BROWN: (u8, u8, u8) = (164, 173, 199);
/// `Fonts_BrightYellowColor` (`fonts.cpp`).
pub const YELLOW: (u8, u8, u8) = (162, 8, 199);
/// `Fonts_BrightSilverColor` (`fonts.cpp`).
pub const SILVER: (u8, u8, u8) = (162, 172, 199);
/// `Fonts_GoldColor` (`fonts.cpp:24`) — the default `Text_TextBox`/button caption
/// color (`base`, `outline`, `shadow`).
pub const GOLD: (u8, u8, u8) = (165, 175, 199);

// ---------------------------------------------------------------------------
// GameConfigMenu: panels and titles
// ---------------------------------------------------------------------------

/// Options screen background — `OPTNFRM`.
pub const OPTIONS_BACKGROUND: &str = "OPTNFRM";
/// Team selection background — `CHOSPLYR`.
pub const PLAYERS_BACKGROUND: &str = "CHOSPLYR";

/// Six `bg_panels` panels (`gameconfigmenu.cpp:93`): 200×190.
pub const CONFIG_PANELS: [PixelRect; 6] = [
    PixelRect::new(6, 38, 200, 190),
    PixelRect::new(216, 38, 200, 190),
    PixelRect::new(426, 38, 200, 190),
    PixelRect::new(6, 233, 200, 190),
    PixelRect::new(216, 233, 200, 190),
    PixelRect::new(426, 233, 200, 190),
];

/// One `game_config_menu_items[i]` title (`gameconfigmenu.hpp:61`).
#[derive(Debug, Clone, Copy)]
pub struct ConfigItem {
    /// `bounds` rectangle.
    pub rect: PixelRect,
    /// Text (English `en-US`).
    pub text: &'static str,
}

macro_rules! ci {
    ($ulx:expr, $uly:expr, $lrx:expr, $lry:expr, $text:expr) => {
        ConfigItem {
            rect: PixelRect::new($ulx, $uly, $lrx - $ulx, $lry - $uly),
            text: $text,
        }
    };
}

/// 71 options screen titles — a verbatim transfer of the
/// `game_config_menu_items`.
pub const CONFIG_ITEMS: [ConfigItem; 71] = [
    ci!(230, 5, 409, 25, "Options Menu"),
    ci!(19, 50, 199, 70, "Computer Opponent"),
    ci!(230, 50, 409, 70, "Turn Timers"),
    ci!(439, 50, 619, 70, "Play Mode"),
    ci!(19, 245, 199, 265, "Starting Credit"),
    ci!(230, 245, 409, 265, "Resource Levels"),
    ci!(439, 245, 619, 265, "Victory Condition"),
    ci!(56, 85, 156, 100, "Clueless"),
    ci!(56, 100, 156, 115, "Apprentice"),
    ci!(56, 115, 156, 130, "Average"),
    ci!(56, 130, 156, 145, "Expert"),
    ci!(56, 145, 156, 160, "Master"),
    ci!(56, 160, 156, 175, "God"),
    ci!(227, 85, 307, 105, "Turn Limit:"),
    ci!(331, 85, 411, 105, "End Turn:"),
    ci!(227, 105, 307, 120, "No Limit"),
    ci!(227, 120, 307, 135, "60 seconds"),
    ci!(227, 135, 307, 150, "120"),
    ci!(227, 150, 307, 165, "180"),
    ci!(227, 165, 307, 180, "240"),
    ci!(227, 180, 307, 195, "300"),
    ci!(227, 195, 307, 210, "360"),
    ci!(331, 105, 411, 120, "None"),
    ci!(331, 120, 411, 135, "15 seconds"),
    ci!(331, 135, 411, 150, "30"),
    ci!(331, 150, 411, 165, "45"),
    ci!(331, 165, 411, 180, "60"),
    ci!(331, 180, 411, 195, "75"),
    ci!(331, 195, 411, 210, "90"),
    ci!(480, 90, 580, 110, "Turn Based"),
    ci!(480, 115, 580, 145, "Simultaneous Moves"),
    ci!(24, 285, 114, 300, "None"),
    ci!(24, 305, 114, 320, "Low"),
    ci!(24, 325, 114, 340, "Limited"),
    ci!(24, 345, 114, 360, "Normal"),
    ci!(24, 365, 114, 380, "High"),
    ci!(24, 385, 114, 400, "Too Much!"),
    ci!(144, 285, 194, 300, "0"),
    ci!(144, 305, 194, 320, "50"),
    ci!(144, 325, 194, 340, "100"),
    ci!(144, 345, 194, 360, "150"),
    ci!(144, 365, 194, 380, "200"),
    ci!(144, 385, 194, 400, "250"),
    ci!(229, 280, 409, 292, "Raw Materials:"),
    ci!(229, 315, 409, 327, "Fuel:"),
    ci!(229, 350, 409, 362, "Gold:"),
    ci!(229, 385, 409, 397, "Alien Derelicts:"),
    ci!(225, 292, 287, 304, "Poor"),
    ci!(288, 292, 352, 304, "Medium"),
    ci!(351, 292, 413, 304, "Rich"),
    ci!(225, 327, 287, 339, "Poor"),
    ci!(288, 327, 352, 339, "Medium"),
    ci!(351, 327, 413, 339, "Rich"),
    ci!(225, 362, 287, 374, "Poor"),
    ci!(288, 362, 352, 374, "Medium"),
    ci!(351, 362, 413, 374, "Rich"),
    ci!(225, 397, 287, 409, "None"),
    ci!(288, 397, 352, 409, "Rare"),
    ci!(351, 397, 413, 409, "Common"),
    ci!(427, 285, 529, 305, "Duration:"),
    ci!(529, 285, 633, 305, "Score:"),
    ci!(447, 305, 507, 320, "Short"),
    ci!(447, 325, 507, 340, "Medium"),
    ci!(447, 345, 507, 360, "Long"),
    ci!(551, 305, 611, 320, "Low"),
    ci!(551, 325, 611, 340, "Medium"),
    ci!(551, 345, 611, 360, "High"),
    ci!(447, 370, 507, 390, ""),
    ci!(551, 370, 611, 390, ""),
    ci!(447, 390, 507, 410, "turns"),
    ci!(551, 390, 611, 410, "points"),
];

/// Difficulty descriptions — `game_config_menu_difficulty_descriptions`
/// (`gameconfigmenu.cpp:155`), drawn at `(19,170)` 180×60.
pub const DIFFICULTY_DESCRIPTIONS: [&str; 6] = [
    "Very easy opponent with no advanced tactics or strategies, and a 25% penalty to building.",
    "Basic opponent with some advanced tactics, and no building penalty.",
    "Fairly clever opponent with some advanced strategies and nastier tactics.",
    "Smartest opponent available, with no advantages.",
    "Smartest opponent with a small (25%) bonus to production.",
    "Merciless opponent with a 50% bonus to production.",
];

/// Difficulty description: rectangle.
pub const DIFFICULTY_DESCRIPTION: PixelRect = PixelRect::new(19, 170, 180, 60);

/// Turn timer values (`game_config_menu_controls[6..13]`, rows 15..21).
pub const TIMER_VALUES: [u32; 7] = [0, 60, 120, 180, 240, 300, 360];
/// End-of-turn timer values (rows 22..28).
pub const ENDTURN_VALUES: [u32; 7] = [0, 15, 30, 45, 60, 75, 90];
/// Starting credits (rows 37..42).
pub const CREDIT_VALUES: [u32; 6] = [0, 50, 100, 150, 200, 250];
/// Victory condition by turns (rows 61..63) → (type, limit).
pub const VICTORY_DURATION_VALUES: [(VictoryType, i32); 3] = [
    (VictoryType::Duration, 100),
    (VictoryType::Duration, 200),
    (VictoryType::Duration, 400),
];
/// Victory condition by score (rows 64..66) → (type, limit).
pub const VICTORY_SCORE_VALUES: [(VictoryType, i32); 3] = [
    (VictoryType::Score, 200),
    (VictoryType::Score, 400),
    (VictoryType::Score, 800),
];

/// Player name field — the free space of the `OPTNFRM` bottom row.
///
/// A Rust-client extension (the oracle sets the name in `Preferences`), so the
/// Multiplayer Setup Menu's `Options` sub-screen does not draw it
/// ([`OptionsView::name`] is `None` there).
pub const NAME_FIELD: PixelRect = PixelRect::new(16, 444, 320, 22);

/// `Cancel` button of `GameConfigMenu` (`game_config_menu_controls[48]`, `MNUBTN4U`).
pub const OPTIONS_CANCEL: PixelRect = PixelRect::new(354, 438, 109, 40);
/// `?` button of `GameConfigMenu` (`game_config_menu_controls[49]`, `MNUBTN5U`).
pub const OPTIONS_HELP: PixelRect = PixelRect::new(465, 438, 48, 40);
/// `Done` button of `GameConfigMenu` (`game_config_menu_controls[50]`, `MNUBTN6U`).
pub const OPTIONS_DONE: PixelRect = PixelRect::new(514, 438, 109, 40);

// ---------------------------------------------------------------------------
// PlanetSelectMenu
// ---------------------------------------------------------------------------

/// Screen title (`planet_select_menu_screen_title`).
pub const PLANET_TITLE: PixelRect = PixelRect::new(230, 6, 180, 20);
/// Selected planet name (`planet_select_menu_planet_name`).
pub const PLANET_NAME: PixelRect = PixelRect::new(16, 61, 150, 20);
/// Planet description (`planet_select_menu_planet_description`).
pub const PLANET_DESCRIPTION: PixelRect = PixelRect::new(41, 350, 561, 60);
/// Big planet picture — `WindowManager_LoadBigImage(SNOW_PIC + world/6)`,
/// for `SNOW_PIC`/`CRTR_PIC`/`GREN_PIC`/`DSRT_PIC` the origin is (26, 98).
pub const PLANET_PICTURE: (i32, i32) = (26, 98);
/// Planet group switch arrows (`MNULAROU`/`MNURAROU`), (60,248)/(92,248).
pub const PLANET_ARROW_LEFT: PixelRect = PixelRect::new(60, 248, 30, 22);
/// Right arrow.
pub const PLANET_ARROW_RIGHT: PixelRect = PixelRect::new(92, 248, 30, 22);
/// Six minimap slots (`planet_select_menu_controls[0..6]`, 112×112).
pub const PLANET_SLOTS: [PixelRect; 6] = [
    PixelRect::new(192, 51, 112, 112),
    PixelRect::new(330, 51, 112, 112),
    PixelRect::new(469, 51, 112, 112),
    PixelRect::new(192, 189, 112, 112),
    PixelRect::new(330, 189, 112, 112),
    PixelRect::new(469, 189, 112, 112),
];

/// Bottom row buttons of the planet screen (`planet_select_menu_controls[8..12]`).
pub const PLANET_BUTTONS: [(PixelRect, &str, usize); 4] = [
    (PixelRect::new(243, 438, 109, 40), "Random", 4),
    (PixelRect::new(354, 438, 109, 40), "Cancel", 4),
    (PixelRect::new(465, 438, 48, 40), "?", 5),
    (PixelRect::new(514, 438, 109, 40), "Done", 6),
];

/// Names of the 24 planets — `menu_planet_names` (`planetselectmenu.cpp:120`).
pub const PLANET_NAMES: [&str; 24] = [
    "Snowcrab",
    "Frigia",
    "Ice Berg",
    "The Cooler",
    "Ultima Thule",
    "Long Floes",
    "Iron Cross",
    "Splatterscape",
    "Peak-a-boo",
    "Valentine's Planet",
    "Three Rings",
    "Great divide",
    "New Luzon",
    "Middle Sea",
    "High Impact",
    "Sanctuary",
    "Islandia",
    "Hammerhead",
    "Freckles",
    "Sandspit",
    "Great Circle",
    "Long Passage",
    "Flash Point",
    "Bottleneck",
];

/// Descriptions of the 24 planets — `menu_planet_descriptions` (`planetselectmenu.cpp:116`).
pub const PLANET_DESCRIPTIONS: [&str; 24] = [
    "This world is named for the shape of its only landmass. If participants on this world are placed too close together, a production strategy is unlikely to work.\nNumber of Participants: Two to three participants is preferable.\nGame Time: Games on this land mass can be very short unless the combatants are well separated.",
    "This area is likely to need a full deployment of land, sea, and air forces. A force starting on the same land mass as another might abandon their base camp and striking out for another land mass to start over.\nNumber of Participants: two to four can be easily accommodated.\nGame Time: Games in this area are likely to be long.",
    "These chunks of ice poking up out of the frozen sea are widely enough separated that participants should have plenty of time to build up naval and air forces to pursue their goals.\nNumber of Participants: two to four can be easily accommodated.\nGame Time: Games in this area are likely to be long.",
    "This single land mass with surrounding islands is so small that two participants starting on the mass makes immediate contact with the enemy very likely. Start on one of the outlying islands to gain plenty of time for force increase.\nNumber of Participants: Two to three participants is preferable.\nGame Time: Games in this area can be very short.",
    "Participants who land on one of the smaller land masses should have plenty of time to build production before encountering an opponent. Landing two on the same land mass will cause instant combat.\nNumber of Participants: two to four can be easily accommodated.\nGame Time: Games in this area are likely to be long.",
    "The nature of this land mass makes construction of water platforms mandatory for a successful colonization. The chance of a preemptive strike by an opponent is high, though not as high as from other single-land areas.\nNumber of Participants: Two to three participants is preferable.\nGame Time: Games in this area should be of medium to long length.",
    "A starting position on one of the outlying islands almost ensures a long time for buildup before contact is made with an enemy.\nNumber of Participants: two to four can be easily accommodated.\nGame Time: A long game unless the participants are all started in close proximity on the main continent.",
    "This archipelago of closely placed islands could be the scene of an entirely land and bridge based campaign, though sea and air assets would be useful.\nNumber of Participants: two to four can be easily accommodated.\nGame Time: Likely to be long unless there are only two participants and they both land on the same island.",
    "Only these few islands peak up from the omnipresent muddy seas of this world. The islands are sufficiently scattered that sea and air elements are necessary for any successful endeavor.\nNumber of Participants: two to four can be easily accommodated.\nGame Time: This is likely to be a long campaign.",
    "Named for the heart-shaped great lake in the center of the land mass, this world can be won by land and air forces alone, but the use of sea forces in the central lake could be crucial.\nNumber of Participants: Two to four can be easily accommodated.\nGame Time: This is likely to be a long campaign.",
    "The name of this world refers to the three lakes encompassed by the otherwise solid land mass of the world. There is a chance that a production-first strategy can run afoul of a preemptive strike by another participant.\nNumber of Participants: Two to three participants is preferable.\nGame Time: Probably short.",
    "This world has a lot of space and virtually every land mass has plenty of room for large armies. Depending on initial placements, the islands might see no activity at all. If every place is populated, expect intense seaborne combats.\nNumber of Participants: two to four can be easily accommodated.\nGame Time: Most games in this location will be long.",
    "This archipelago is tightly grouped in the middle of the planetary sea. There are opportunities for extensive air and sea resources, though an entirely land-and-air-based campaign could be successful.\nNumber of Participants: Two to three participants is preferable.\nGame Time: varies greatly depending on the landing points of the participants.",
    "The useful parts of this world are split apart by a central sea. Control of the central sea with seaborne assets will be essential unless the participants all land on the same continent.\nNumber of Participants: two to four can be easily accommodated.\nGame Time: will be long unless two participants land close together.",
    "This world is generally resourceless except for the region around the impact crater from a major asteroid strike. A combatant can win using just land and air forces. However, control of the inner sea could be important.\nNumber of Participants: two to four can be easily accommodated.\nGame Time: the game can be very long.",
    "This archipelago with a slice of mainland is suited to a balanced combined arm force with extensive resource building. Taking sanctuary from the incessant naval action on the slice of mainland is a legitimate tactic, of course.\nNumber of Participants: Two to three participants is preferable.\nGame Time: The game will probably be long.",
    "This archipelago is best suited to a concentration on sea borne forces. Extensive engineering will be necessary to create areas for proper exploitation of the planetary resources.\nNumber of Participants: two to four can be easily accommodated.\nGame Time: The necessary construction makes this a long game.",
    "The extensive land area on this planet makes it ideal for extensive land-based warfare. Sea borne assets may play a necessary but secondary role, depending on initial placement.\nNumber of Participants: two to four can be easily accommodated.\nGame Time: this is likely to be a long game.",
    "This planet gets its name from its appearance when seen from space. The mountains jutting out of the desert give it a decidedly freckled appearance. There might be extensive use of naval assets, or none.\nNumber of Participants: two to four can be easily accommodated.\nGame Time: Most games in this location will be long games.",
    "Very few lumps of sand poke out of the ocean on this planet. Its situation demands heavy use of water platforms and naval assets. Two participants are very unlikely to end up on the same land mass.\nNumber of Participants: Two to three participants is preferable.\nGame Time: Most games in this location will be long games.",
    "Like any other world where all the land is connected, this can be very risky for a high-production strategy. However, its size does give some protection against a preemptive strike by another participant.\nNumber of Participants: two to four can be easily accommodated.\nGame Time: medium to long unless participants' landing points are close.",
    "The sea passage that separates the two main land masses makes naval action likely here. Those who wish to follow a production strategy might land on the island to the north east.\nNumber of Participants: two to four can be easily accommodated.\nGame Time: this is likely to be a long game.",
    "The central island of this planet makes a natural battleground for all participants, whether they start there or not. Start on one of the corner lands to gain a reasonable amount of time for a strategic buildup.\nNumber of Participants: two to four can be easily accommodated.\nGame Time: Games on this world are likely to be very long.",
    "This world gets its name from the land bottleneck controllable by sea forces and the sea bottleneck controllable by land forces. Both are in the center of the map. Extensive use of all forces is likely in this location.\nNumber of Participants: two to four can be easily accommodated.\nGame Time: Most games on this world are likely to be very long.",
];

// ---------------------------------------------------------------------------
// ChoosePlayerMenu
// ---------------------------------------------------------------------------

/// Team selection screen title (`choose_player_menu_titles[0]`).
pub const PLAYERS_TITLE: PixelRect = PixelRect::new(230, 6, 180, 20);

/// Column titles `choose_player_menu_titles[1..6]`.
pub const PLAYER_HEADERS: [(PixelRect, &str); 5] = [
    (PixelRect::new(61, 31, 80, 20), "Team"),
    (PixelRect::new(162, 31, 79, 20), "Human"),
    (PixelRect::new(272, 31, 79, 20), "Computer"),
    (PixelRect::new(380, 31, 79, 20), "None"),
    (PixelRect::new(497, 31, 79, 20), "Clan"),
];

/// Width of the badge strip when an **external** driver label is drawn (cycle 6).
///
/// The strip may extend into the empty gap between the `Computer` and `None` columns:
/// rows step by 92 px while a button is 71 px high, so the badge line crosses no art.
/// The `builtin` badge keeps the 55-px [`player_driver_badge_rect`] geometry, so the
/// `CHOSPLYR` golden frames (drawn with the default `builtin` slot) do not change.
pub const DRIVER_BADGE_EXTERNAL_WIDTH: i32 = 110;

/// Bottom row buttons of the team screen (`choose_player_menu_controls[16..19]`).
pub const PLAYER_BUTTONS: [(PixelRect, &str, usize); 3] = [
    (PixelRect::new(354, 438, 109, 40), "Cancel", 4),
    (PixelRect::new(465, 438, 48, 40), "?", 5),
    (PixelRect::new(514, 438, 109, 40), "Done", 6),
];

// ---------------------------------------------------------------------------
// ClanSelectMenu
// ---------------------------------------------------------------------------

/// Clan selection screen background (`CLANSEL`).
pub const CLAN_BACKGROUND: &str = "CLANSEL";
/// Title `clan_select_menu_screen_title`.
pub const CLAN_TITLE: PixelRect = PixelRect::new(230, 6, 180, 20);
/// Eight `CH_CN1_U`…`CH_CN8_U` cards 91×86
/// (`clan_select_menu_controls[0..8]`; `lrx/lry` in C++ are zero, the size is taken
/// from the picture — 91×86).
pub const CLAN_SLOTS: [PixelRect; 8] = [
    PixelRect::new(46, 44, 91, 86),
    PixelRect::new(201, 44, 91, 86),
    PixelRect::new(355, 44, 91, 86),
    PixelRect::new(510, 44, 91, 86),
    PixelRect::new(46, 194, 91, 86),
    PixelRect::new(201, 194, 91, 86),
    PixelRect::new(355, 194, 91, 86),
    PixelRect::new(510, 194, 91, 86),
];
/// Clan labels under the cards (`clan_select_menu_clan_icons`).
pub const CLAN_NAME_RECTS: [PixelRect; 8] = [
    PixelRect::new(32, 140, 110, 20),
    PixelRect::new(188, 140, 110, 20),
    PixelRect::new(344, 140, 110, 20),
    PixelRect::new(497, 140, 110, 20),
    PixelRect::new(32, 290, 110, 20),
    PixelRect::new(188, 290, 110, 20),
    PixelRect::new(344, 290, 110, 20),
    PixelRect::new(497, 290, 110, 20),
];
/// Clan names in `TeamClan` order (1 — The Chosen … 8 — Axis Inc.).
pub const CLAN_NAMES: [&str; 8] = [
    "The Chosen",
    "Crimson Path",
    "Von Griffin",
    "Ayers Hand",
    "Musashi",
    "Sacred Eight",
    "Seven Knights",
    "Axis Inc.",
];
/// `ClanSelectMenu` bottom row (`clan_select_menu_controls[8..12]`).
pub const CLAN_BUTTONS: [(PixelRect, &str, usize); 4] = [
    (PixelRect::new(243, 438, 109, 40), "Random", 3),
    (PixelRect::new(354, 438, 109, 40), "Cancel", 4),
    (PixelRect::new(465, 438, 48, 40), "?", 5),
    (PixelRect::new(514, 438, 109, 40), "Done", 6),
];

/// A control of `ClanSelectMenu` (`clan_select_menu_controls`,
/// `clanselectmenu.cpp:105-109`): eight cards, `Random`, `Cancel`, `?`, `Done`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClanControl {
    /// One of the eight clan cards (`CLN1…CLN8`), index `0..7`.
    Card(usize),
    /// `Random` — no clan chosen (`TEAM_CLAN_RANDOM`).
    Random,
    /// `Cancel` — discard the pick and return.
    Cancel,
    /// `?` — the `CLAN_SETUP` help section.
    Help,
    /// `Done` — commit the highlighted card.
    Done,
}

/// The `ClanSelectMenu` control under the point.
pub fn clan_control_at(x: i32, y: i32) -> Option<ClanControl> {
    if let Some(index) = CLAN_SLOTS.iter().position(|rect| rect.contains(x, y)) {
        return Some(ClanControl::Card(index));
    }

    let index = CLAN_BUTTONS
        .iter()
        .position(|(rect, _, _)| rect.contains(x, y))?;

    Some(match index {
        0 => ClanControl::Random,
        1 => ClanControl::Cancel,
        2 => ClanControl::Help,
        _ => ClanControl::Done,
    })
}

/// The oracle control index of a `ClanSelectMenu` control
/// (`clan_select_menu_controls` order: cards, `Random`, `Cancel`, `?`, `Done`).
pub const fn clan_control_index(control: ClanControl) -> usize {
    match control {
        ClanControl::Card(index) => index,
        ClanControl::Random => 8,
        ClanControl::Cancel => 9,
        ClanControl::Help => 10,
        ClanControl::Done => 11,
    }
}

/// Clan archetype description under the cards — `Clans::GetDescription`
/// (`SC_CLANS` `description.en-US`), drawn by
/// `ClanSelectMenu::DrawClanUpgrades` (`clanselectmenu.cpp:214-216`).
pub const CLAN_DESCRIPTIONS: [&str; 8] = [
    "Better Air Units:",
    "Better Sea Units:",
    "Improved Espionage:",
    "Better Missile Units:",
    "Better Armored Vehicles:",
    "Better Fast Units:",
    "Better Defense:",
    "Extra constructors and engineers (depends on budget):",
];

/// Left edge of the `clan_select_menu_screen_text` area (41,350)-(610,409).
pub const CLAN_TEXT_X: i32 = 41;
/// Top of the text area — `MENU_TITLE_ITEM_DEF(41, 350, 610, 409)`.
pub const CLAN_TEXT_TOP: i32 = 350;
/// Width of the text area: `610 - 41`.
pub const CLAN_TEXT_WIDTH: i32 = 569;
/// Line step — `GNW_TEXT_FONT_5` height (`Text_GetHeight`).
pub const CLAN_TEXT_LINE: i32 = 10;
/// How many bonus lines fit into (350,409): description at 362 and a 3-line
/// bonus block from 374 to 404.
pub const CLAN_BONUS_LINES: usize = 3;

/// `_(7f53)` (`language.json`, en-US) — `ClanSelectMenu::SelectMenuItems` for
/// `TEAM_CLAN_RANDOM`: no clan chosen, the computer picks one at random.
pub const MSG_NO_CLAN_CHOSEN: &str = "No clan chosen - computer will choose a clan at random.";

/// `Clans::AttributeID` → displayed attribute, in `DrawClanUpgrades` order
/// (`clanselectmenu.cpp:166-169`): the C++ array index maps to the unit
/// attribute through `Clans::GetUnitTradeoff`, here the target `ATTRIB_*` index
/// and its `_(…)` english name are spelled out directly.
const CLAN_ATTRIB_DISPLAY: [(u8, &str); 13] = [
    (max_core::unit_values::ATTRIB_TURNS, "turns"),
    (max_core::unit_values::ATTRIB_HITS, "hits"),
    (max_core::unit_values::ATTRIB_ARMOR, "armor"),
    (max_core::unit_values::ATTRIB_ATTACK, "attack"),
    (max_core::unit_values::ATTRIB_MOVE_AND_FIRE, "reload"),
    (max_core::unit_values::ATTRIB_SPEED, "speed"),
    (max_core::unit_values::ATTRIB_RANGE, "range"),
    (max_core::unit_values::ATTRIB_ROUNDS, "rounds"),
    (max_core::unit_values::ATTRIB_SCAN, "scan"),
    (max_core::unit_values::ATTRIB_STORAGE, "storage"),
    (max_core::unit_values::ATTRIB_AMMO, "ammo"),
    (max_core::unit_values::ATTRIB_ATTACK_RADIUS, "area"),
    (max_core::unit_values::ATTRIB_AGENT_ADJUST, "disable"),
];

/// `ChoosePlayerMenu::EventDone` messages.
///
/// `_(bc94)` — two participants are required; `_(06ec)` — hot-seat requires two humans.
pub const MSG_TWO_PLAYERS: &str = crate::hotseat::MSG_TWO_PLAYERS;
/// Hot-seat message: at least two humans are required (`_(06ec)`).
pub const MSG_HOT_SEAT_TWO_HUMANS: &str = MSG_TWO_HUMANS;

/// Setup screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupScreen {
    /// `GameConfigMenu`.
    Options,
    /// `PlanetSelectMenu`.
    Planet,
    /// `ChoosePlayerMenu`.
    Players,
    /// `ClanSelectMenu` — team clan selection.
    Clan,
}

/// Transition from the setup form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupTransition {
    /// Just redraw.
    None,
    /// Back to the menu/to the previous screen.
    Back,
    /// Open the help window (`HelpMenu`) over the setup screen.
    Help(crate::helpmenu::HelpSection),
    /// Start the match with these settings.
    Start(Box<LocalSetup>),
}

/// Driver badge of a `Computer` slot on the `Players` screen (`ai-plugin-design.md`
/// §6.3).
///
/// The driver is port-only state (the oracle has no plugin AI), so the original
/// `CHOSPLYR` art cannot show it. The badge is drawn under the slot's `Computer`
/// button, i.e. it is visible without `--debug-text` — the owner sees the result of
/// the right click at once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverBadge {
    /// Short label of the driver state: `builtin`, `plugin`, the training profile
    /// (`bt-tree combined_arms`), or the LLM model name (`deepseek-chat`, §6.3).
    pub label: String,
    /// The slot is led from outside (`plugin`/`llm`); the badge is highlighted.
    pub external: bool,
}

/// Setup form state (all three screens).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameSetupForm {
    /// Current screen.
    pub screen: SetupScreen,
    /// Match settings (timer, planet, team types…).
    pub setup: LocalSetup,
    /// M-HS: the form is opened by the `Hot Seat Game` item (`is_single_player = false`).
    pub hot_seat: bool,
    /// Name editing is in progress.
    pub editing_name: bool,
    /// The victory condition field is being edited (which type: `Duration`/`Score`).
    pub editing_victory: Option<VictoryType>,
    /// Victory condition edit buffer.
    pub victory_text: String,
    /// Status/error line.
    pub status: String,
    /// Planet minimap cache (112×112 RGBA).
    pub minimaps: Vec<Option<Vec<u8>>>,
    /// Where to load `.WRL` from (game data directory).
    pub world_dir: PathBuf,
    /// The team for which `ClanSelectMenu` is open.
    pub clan_team: usize,
    /// The clan chosen in `ClanSelectMenu` (applied on Done/Random).
    pub clan_selection: max_core::enums::TeamClan,
    /// Models the `llm` section of `settings.jsonc` offers (N11), in cycle order.
    ///
    /// Empty — no LLM model is configured, so the right click stays
    /// `builtin` → `plugin` → `bt-tree` → `llm.<model>`. The full provider document
    /// stays in the application; the
    /// form keeps only the plain id/model pairs (so `GameSetupForm` stays `Eq`).
    pub llm_models: Vec<crate::llm::LlmModelOption>,
    /// Cycle 6: the `drivers.bt_tree` settings of `settings.jsonc`.
    ///
    /// The `Players` screen shows the slug on the badge and the match start passes
    /// the profile of the **slot's clan** (or the explicit strategy) to the driver,
    /// so the badge is a promise the match keeps
    /// (`analysis/glow-clan-landing.md` §2).
    pub bt_tree: crate::settings::BtTreeSettings,
    /// The scenario chosen before these screens (`GameSetupMenu_Menu`, the
    /// `MULTI_PLAYER_SCENARIO` branch of `menu.cpp:2074-2093`).
    ///
    /// `Some` — the form configures the players and the turn timers of an already
    /// chosen mission: `Done` returns [`SetupTransition::Start`] with the setup and
    /// the driver starts the mission instead of generating a new world, and the
    /// `Planet` screen is skipped because a mission file carries its own map.
    /// `None` — the ordinary `Custom Game`/`Hot Seat Game` flow.
    pub mission: Option<crate::mission::MissionStartRequest>,
}

impl Default for GameSetupForm {
    fn default() -> Self {
        Self {
            screen: SetupScreen::Options,
            setup: LocalSetup::default(),
            hot_seat: false,
            editing_name: false,
            editing_victory: None,
            victory_text: String::new(),
            status: String::new(),
            minimaps: (0..24).map(|_| None).collect(),
            world_dir: PathBuf::from("origins/max-original"),
            clan_team: 0,
            clan_selection: max_core::enums::TeamClan::Random,
            llm_models: Vec::new(),
            bt_tree: crate::settings::BtTreeSettings::default(),
            mission: None,
        }
    }
}

impl GameSetupForm {
    /// Form with the data directory (for planet minimaps).
    pub fn with_world_dir(world_dir: impl Into<PathBuf>) -> Self {
        Self {
            world_dir: world_dir.into(),
            ..Self::default()
        }
    }

    /// **Hot-seat** form (`menu_custom_game_menu(false)`).
    ///
    /// Initial values of `menu_choose_player_menu_loop` (`menu.cpp:1883`):
    /// RED — human, GREEN — human, BLUE/GRAY — empty.
    pub fn hot_seat() -> Self {
        let mut form = Self {
            hot_seat: true,
            ..Self::default()
        };

        form.setup.hot_seat = true;
        form.setup.team_types = hot_seat_default_teams();
        form
    }

    /// Team screen title: `_(5512)` / `_(55c8)`.
    pub fn players_title(&self) -> &'static str {
        if self.hot_seat {
            TITLE_HOT_SEAT
        } else {
            TITLE_SINGLE
        }
    }

    /// Selected planet index (`0..23`).
    pub fn world(&self) -> usize {
        self.setup.world.clamp(0, 23) as usize
    }

    /// First planet of the current group (`(world / 6) * 6`).
    pub fn world_group_first(&self) -> usize {
        (self.world() / 6) * 6
    }

    /// Index of the selected turn timer row (`timer` → row).
    pub fn timer_index(&self) -> usize {
        TIMER_VALUES
            .iter()
            .rposition(|value| self.setup.timer >= *value)
            .unwrap_or(0)
    }

    /// End-of-turn timer row index.
    pub fn endturn_index(&self) -> usize {
        ENDTURN_VALUES
            .iter()
            .rposition(|value| self.setup.endturn >= *value)
            .unwrap_or(0)
    }

    /// Starting credits row index.
    pub fn credit_index(&self) -> usize {
        CREDIT_VALUES
            .iter()
            .rposition(|value| self.setup.start_gold >= *value)
            .unwrap_or(0)
    }

    /// Victory condition index in the `Duration` group (0..2).
    pub fn duration_index(&self) -> usize {
        VICTORY_DURATION_VALUES
            .iter()
            .rposition(|(kind, limit)| {
                *kind == VictoryType::Duration
                    && self.setup.victory_type == VictoryType::Duration
                    && self.setup.victory_limit >= *limit
            })
            .unwrap_or(0)
    }

    /// Victory condition index in the `Score` group (0..2).
    pub fn score_index(&self) -> usize {
        VICTORY_SCORE_VALUES
            .iter()
            .rposition(|(kind, limit)| {
                *kind == VictoryType::Score
                    && self.setup.victory_type == VictoryType::Score
                    && self.setup.victory_limit >= *limit
            })
            .unwrap_or(0)
    }

    /// Apply the default settings from `--player` and the data directory.
    pub fn with_player_name(mut self, name: impl Into<String>) -> Self {
        self.setup.player_name = name.into();
        self
    }

    /// Sets `team_types` (for tests/re-entry).
    pub fn with_team_types(mut self, team_types: [TeamKind; LOCAL_TEAM_COUNT]) -> Self {
        self.setup.team_types = team_types;
        self
    }

    /// Loads the minimaps of the current planet group (if `.WRL` is on disk).
    ///
    /// The render order repeats `Menu_LoadPlanetMinimap` (`menu.cpp:663`):
    /// each `.WRL` palette index is translated into the window palette
    /// (`Color_MapColor` with a full scan). Both palettes are 8-bit here, so the
    /// C++ `/4` normalisation of the 6-bit storage is not applied
    /// ([`load_minimap`]).
    pub fn ensure_minimaps(&mut self, window_palette: Option<&crate::panels::UiPalette>) {
        let Some(palette) = window_palette else {
            return;
        };

        let first = self.world_group_first();

        for offset in 0..6 {
            let world = first + offset;

            if world >= WORLD_ASSETS.len() || self.minimaps[world].is_some() {
                continue;
            }

            if let Some(image) = load_minimap(&self.world_dir, world, palette) {
                self.minimaps[world] = Some(image);
            }
        }
    }

    /// Match status: updates the field and returns the transition.
    fn fail(&mut self, message: &str) -> SetupTransition {
        self.status = message.to_string();
        SetupTransition::None
    }

    /// Text → victory limit (`GameConfigMenu::UpdateTextEdit`):
    /// `victory_type = active_text_edit_index - 46`, `victory_limit` — the number.
    fn apply_victory_text(&mut self) {
        if let Some(kind) = self.editing_victory.take() {
            if let Ok(value) = self.victory_text.trim().parse::<i32>() {
                self.setup.victory_limit = value.clamp(0, 99_999);
            }
            self.setup.victory_type = kind;
        }
    }
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "setup_tests.rs"]
mod tests;
