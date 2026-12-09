//! `NetworkMenu` — the Multiplayer Setup Menu (`MULTGAME`), host and join.
//!
//! Oracle: `NetworkMenu::Init/DrawScreen/DrawTextWindow/DrawJars/DrawJoinScreen`
//! (`origins/max-cpp-port/src/networkmenu.cpp:277-1296`) and the 24 controls declared in
//! `networkmenu.hpp:73-98`. The original calls this screen the *Multiplayer Setup Menu*
//! (help sections `MULTI_PLAYER_SETUP` / `MULTI_PLAYER_SETUP_CLIENT`, `networkmenu.cpp:579`).
//!
//! One class serves both modes (`is_host_mode`), and so does this module:
//!
//! * **host** — the player name field, the clan button, the party settings window
//!   (`Game Setup:` lines), the `Map`/`Load`/`Scenarios` buttons, the four team
//!   jars, the two chat bars and `Options`/`Cancel`/`?`/`Start`;
//! * **join** — the same name/clan/chat/bottom row, but the settings window holds
//!   the host rows of the packet-28 discovery list (`NETWORK_MAX_HOSTS_PER_PAGE` = 8,
//!   20 px rows with `COLOR_GREEN` separators); a click on a host joins it, after
//!   which the screen shows the host's party settings and the jars and enables
//!   `Ready` (`client_state == 1`, `networkmenu.cpp:871`).
//!
//! # One screen over both transports
//!
//! The screen is a pure projection of the lobby state the application keeps:
//! [`NetworkMenuForm::from_host_lobby`] reads `HostLobby::status`/`roster`
//! (the P2P host, `PLAN-host-mode.md` §5 H2) and [`NetworkMenuForm::from_lobby_info`]
//! reads [`crate::net::LobbyInfo`] (the guest's packet 30). The party settings are
//! the `LobbyGameSettings` block both transports carry in packets 30/37 — exactly
//! the `ini_*` values `NetworkMenu::DrawTextWindow` prints.
//!
//! # Live P2P host and join (`PLAN-host-mode.md` §5 H5)
//!
//! Both modes are **live** on this screen ([`crate::host::LiveHostLobby`],
//! [`crate::ui::UiContext::live_host`]):
//!
//! * entering the **host** mode binds the ENet server and the packet-28 discovery
//!   beacon ([`max_net::discovery`]; the oracle's `Remote_Lobby`), keeps the server
//!   lobby running while the screen is open and projects its roster/settings here
//!   on every frame;
//! * `Start` in the live lobby is `Remote_SetupConnection` (`32 → 05 → 34`): once
//!   the gate holds (a second ready human or a computer seat) the host enters its
//!   own match, which is the ordinary lockstep loop;
//! * `Join Network Game` runs the oracle's packet-28 round (broadcast 28, hosts
//!   answer 44) and lists the answering hosts; a click runs 28/29/30 and replaces
//!   the list with the host's packet-30 party, then `Ready` enters the session.
//!
//! # Start and Ready gates
//!
//! [`NetworkMenuForm::is_allowed_to_start_game`] is the oracle
//! `IsAllowedToStartGame` (`networkmenu.cpp:875-887`): a seat of our own, at least
//! two players and every occupied jar in use. A live P2P host uses that gate
//! verbatim — the in-use flag of a guest jar is its packet-35 READY, and a
//! computer jar (`CH_CMP_D`) has no client to send READY, so it always counts as
//! in use. The live lobby binds when the host screen opens
//! (`Remote_Lobby` creates the transport before `NetworkMenu_MenuLoop`), so a solo
//! host keeps the lobby listening with `Start` disabled until a second ready seat
//! (human or computer) appears. The offline party form
//! ([`LobbyAttachment::Party`], the QA driver) obeys the same gate.
//!
//! # Assets
//!
//! `MULTGAME` 640×480, `M_CLAN_U/D` (85×84), `CH_NON_U/D`, `CH_HUM_U/D`,
//! `CH_CMP_U/D` (55×71 jars), `SBLNK_UP/DN` (the `Map`/`Load`/`Scenarios`/`Chat`
//! buttons), `MNUBTN3U…6U` (the bottom row) and the clan emblems `CLN0LOGO…CLN8LOGO`
//! — all classified in `game-assets/ui/controls` and loaded through
//! [`crate::menu::MenuAssets`]. Fonts follow the oracle
//! (`networkmenu.cpp:210-274`, `docs/development/control-reference.md` §3.6):
//! `GNW_TEXT_FONT_5` for the titles, the settings window, the jars, the chat and the
//! `Map`/`Load`/`Scenarios`/`Chat` captions, `GNW_TEXT_FONT_1` for the bottom row.
//!
//! # Divergences (documented, deliberate)
//!
//! * `Map` cycles the 24 worlds in place instead of opening `PlanetSelectMenu`: the
//!   sub-screen return path is the deferred P4 item of
//!   `docs/analysis/network-screens-oracle.md` §4, and the world is the one party
//!   value the screen itself draws (the `Map:` line and the minimap).
//! * `Load`/`Scenarios` report a status line: their sub-screens
//!   (`SaveLoadMenu(MULTI)`, `GameSetupMenu(MULTI_PLAYER_SCENARIO)`) are the
//!   remaining deferred P4 wiring. `Options` is ported: it opens the
//!   `GameConfigMenu` over the party block (`Screen::NetworkOptions`,
//!   [`NetworkOptionsForm`]) and `Done` applies the block to the live lobby with
//!   packet 37 (`networkmenu.cpp:561-567`).
//! * The clan button opens the real `ClanSelectMenu` (`crate::ui::Screen::ClanSelect`,
//!   the setup `draw_clan` screen): the eight cards with their emblems and names,
//!   `Random`/`Cancel`/`?`/`Done`; `Done`/`Random` apply the pick through
//!   [`NetworkMenuForm::apply_clan`] (`NetworkMenu::SetClans`).
//! * The minimap is drawn from the `.WRL` planet map through
//!   [`crate::setup::load_minimap`] (the oracle `Menu_LoadPlanetMinimap`).
//! * Chat sends no packet here: the lobby chat packet 18 of the original belongs to
//!   the transport lobby, which the menu-level screen does not own; the text is kept
//!   in the two chat bars (`chat_input`/`chat_message`).
//! * A party is always a fresh custom multiplayer game (`is_multi_scenario = false`):
//!   the scenario branch of the screen (`Load`/`Scenarios` loading a `.mlt`/`.mts`
//!   save with its `default_team_names`, the pressed clan-button look of
//!   `networkmenu.cpp:219-220`) follows the P4 sub-screen wiring.

use max_net::LobbyGameSettings;
use max_render::buffer::PixelRect;

pub use self::draw::draw_network_menu;
pub use self::form::{derelict_level, resource_level, slot_kind};
pub use self::form::{LobbyAttachment, LobbyHost, NetworkMenuAction, NetworkMenuForm};
pub use self::form::{NetworkField, NetworkMenuMode, TeamSlot, TeamSlotKind};
pub use self::form::{CLAN_COUNT, MAX_HOSTS_PER_PAGE, TEAM_SLOTS};
pub use self::options::{
    draw_network_options, NetworkOptionsAction, NetworkOptionsForm, NetworkOptionsMode,
};

mod draw;
mod form;
mod options;

// ---------------------------------------------------------------------------
// Layout (`networkmenu.hpp:63-105`, C++ 640×480 coordinates)
// ---------------------------------------------------------------------------

/// `Player Name:` label — `network_menu_titles[MENU_ITEM_NAME_LABEL]` (42,48)-(134,61).
pub const NAME_LABEL: PixelRect = PixelRect::new(42, 48, 92, 13);
/// Player name field — `MENU_ITEM_NAME_FIELD` (42,71)-(185,84).
pub const NAME_FIELD: PixelRect = PixelRect::new(42, 71, 143, 13);
/// Clan button `M_CLAN_U` (211,25) 85×84.
pub const CLAN_BUTTON: PixelRect = PixelRect::new(211, 25, 85, 84);
/// Clan emblem anchor inside the button: `Button::Copy(clan_logo, 41, 40)`
/// (`networkmenu.cpp:226`).
pub const CLAN_LOGO_ANCHOR: (i32, i32) = (41, 40);

/// Party settings text window (359,28)-(568,188): 8 rows of 20 px.
pub const TEXT_WINDOW: PixelRect = PixelRect::new(359, 28, 209, 160);
/// Height of one host-jar row of the join list (`NETWORK_MAX_HOSTS_PER_PAGE`).
pub const HOST_ROW_HEIGHT: i32 = 20;
/// `DrawTextLine` left inset (`menu_item->bounds.ulx + 5`, `networkmenu.cpp:691`).
pub const TEXT_LINE_INSET: i32 = 5;
/// `DrawTextLine` line height (`height = 10`, `networkmenu.cpp:1034`).
pub const TEXT_LINE_HEIGHT: i32 = 10;

/// `Map` button `SBLNK_UP` (516,232) 100×30 (`_(119e)`).
pub const MAP_BUTTON: PixelRect = PixelRect::new(516, 232, 100, 30);
/// `Load` button `SBLNK_UP` (516,268) (`_(8a6b)`).
pub const LOAD_BUTTON: PixelRect = PixelRect::new(516, 268, 100, 30);
/// `Scenarios` button `SBLNK_UP` (516,304) (`_(72fa)`).
pub const SCENARIO_BUTTON: PixelRect = PixelRect::new(516, 304, 100, 30);
/// Planet minimap area (355,228)-(469,342) — `MENU_ITEM_MAP_PICT`.
pub const MINIMAP: PixelRect = PixelRect::new(355, 228, 115, 115);
/// Minimap picture size (`Menu_LoadPlanetMinimap` draws 112×112 inside the area).
pub const MINIMAP_SIZE: usize = 112;

/// Four team jars (`CH_NON_U`, 55×71): (75,160), (208,160), (75,278), (208,278).
pub const JARS: [PixelRect; TEAM_SLOTS] = [
    PixelRect::new(75, 160, 55, 71),
    PixelRect::new(208, 160, 55, 71),
    PixelRect::new(75, 278, 55, 71),
    PixelRect::new(208, 278, 55, 71),
];
/// Team jar captions (`MENU_ITEM_TEXT_WINDOW + i`, `networkmenu.hpp:65-70`).
pub const JAR_CAPTIONS: [PixelRect; TEAM_SLOTS] = [
    PixelRect::new(59, 131, 90, 12),
    PixelRect::new(191, 131, 94, 12),
    PixelRect::new(59, 249, 90, 11),
    PixelRect::new(191, 249, 94, 11),
];

/// `Chat` button `SBLNK_UP` (33,369) 100×30 (`_(1baf)`).
pub const CHAT_BUTTON: PixelRect = PixelRect::new(33, 369, 100, 30);
/// Chat input bar (150,377)-(617,392).
pub const CHAT_INPUT: PixelRect = PixelRect::new(150, 377, 467, 15);
/// Chat message bar (150,408)-(617,423).
pub const CHAT_MESSAGE: PixelRect = PixelRect::new(150, 408, 467, 15);
/// `Messages:` label above the chat message bar (`_(6637)`/`_(90a9)`, font 1, (28,403) 106×25).
pub const CHAT_LABEL: PixelRect = PixelRect::new(28, 403, 106, 25);

/// `Options` button `MNUBTN3U` (243,438) 109×40 (`_(d0db)`).
pub const OPTIONS_BUTTON: PixelRect = PixelRect::new(243, 438, 109, 40);
/// `Cancel` button `MNUBTN4U` (354,438) (`_(808a)`).
pub const CANCEL_BUTTON: PixelRect = PixelRect::new(354, 438, 109, 40);
/// `?` button `MNUBTN5U` (465,438) 48×40 (`_(0b5a)`).
pub const HELP_BUTTON: PixelRect = PixelRect::new(465, 438, 48, 40);
/// `Ready` (client) / `Start` (host) `MNUBTN6U` (514,438) — controls 22 and 23 share
/// the rectangle (`networkmenu.hpp:96-97`).
pub const READY_OR_START: PixelRect = PixelRect::new(514, 438, 109, 40);

/// Rust-client status line; the original screen has none, so it is drawn only with
/// the explicit `--debug-text` switch (like every other port status row).
///
/// The row is the text line of the `Messages:` bar (`CHAT_MESSAGE`), vertically
/// centered like the chat message itself. The previous row at y=425 sat between
/// the bar and the `Options`/`Cancel`/`?` buttons and the waiting-lobby text was
/// cut by the button bevel; the message bar is the screen's own message slot, so
/// the lobby status is a message there instead of a floating line.
pub const STATUS: PixelRect = PixelRect::new(150, 411, 467, 12);

/// `Ready` caption (`_(5fa7)`).
pub const READY_LABEL: &str = "Ready";
/// `Start` caption (`_(e4bb)`).
pub const START_LABEL: &str = "Start";
/// `Options` caption (`_(d0db)`).
pub const OPTIONS_LABEL: &str = "Options";
/// `Cancel` caption (`_(808a)`).
pub const CANCEL_LABEL: &str = "Cancel";
/// Help caption (`_(0b5a)`).
pub const HELP_LABEL: &str = "?";
/// `Map` caption (`_(119e)`).
pub const MAP_LABEL: &str = "Maps";
/// `Load` caption (`_(8a6b)`).
pub const LOAD_LABEL: &str = "Load";
/// `Scenarios` caption (`_(72fa)`).
pub const SCENARIOS_LABEL: &str = "Scenarios";
/// `Chat` caption (`_(1baf)`).
pub const CHAT_LABEL_TEXT: &str = "Chat";
/// `Player Name:` label (`_(4869)`).
pub const NAME_LABEL_TEXT: &str = "Player Name:";
/// Join list placeholder while no host answered the packet-28 discovery (`_(5939)`).
pub const SEARCHING_FOR_HOSTS: &str = "Searching for hosts...";
/// `Messages:` label (`_(6637)`).
pub const MESSAGES_TEXT: &str = "Messages:";
/// Empty player name fallback (`_(0cb7)`).
pub const NO_NAME: &str = "No Name";

/// The default party settings of a multiplayer lobby: the same block the P2P host
/// advertises in packet 30 (`HostSessionSettings::lobby_settings`).
pub fn default_party_settings() -> LobbyGameSettings {
    crate::host::HostSessionSettings::default().lobby_settings()
}

#[cfg(test)]
#[path = "networkmenu_tests.rs"]
mod tests;
