//! Client UI framework: menu screens, transitions and drawing.
//!
//! The module is a **pure core** over [`max_render::ui`]:
//!
//! * [`Screen`] — screen state: main menu, game list, game creation form
//!   and the active session;
//! * [`InputEvent`] — what the SDL layer turns into a key/click;
//! * [`Screen::handle_input`] — the transition machine: `MainMenu → CreateForm`,
//!   `MainMenu → JoinList` (via `list_games`), `CreateForm → create_game →
//!   InSession`, `JoinList → InSession`;
//! * [`UiContext`] — screen size, mouse position, status line, the Horizon client
//!   behind the [`MenuClient`] trait and [`AudioPlayer`] for clicks (M6.2);
//! * [`Screen::render`] — the frame without SDL: `render_ui` for menus and the map
//!   (`App::render_frame` → `max_render::map_render`) + the status line for
//!   [`Screen::InSession`].
//!
//! # Testability without the network
//!
//! The network is hidden behind the [`MenuClient`] trait. Tests pass a mock client with
//! predefined [`GameInfo`] and check the transitions; the real client —
//! [`HorizonMenuClient`] — is a synchronous wrapper over the asynchronous
//! [`max_net::HorizonClient`] (each call brings up a short-lived
//! `tokio` runtime). Entering the game — [`Transition::StartSession`]: the network
//! loop execution remains in `main.rs` and reuses
//! [`crate::run_network`].
//!
//! # Keys
//!
//! | Screen | Controls |
//! |---|---|
//! | MainMenu | Up/Down/Tab, Enter, mouse; `c`/`j`/`i`/`r`/`q`; Esc — exit |
//! | JoinList | Up/Down, Enter — join, `r` — refresh, Esc — back, mouse |
//! | CreateForm | Tab/Up/Down — field, input, Left/Right — numbers, Enter — create, Esc — back |
//! | NetworkMenu | the 24 `networkmenu.hpp` controls by click; Enter — `Start`/`Ready`, Esc — `Cancel`, `?` — Help, text entry in the name/chat fields |
//! | ClanSelect | the eight clan cards by click; Random/Cancel/`?`/Done; Enter — `Done`, Esc — `Cancel`, `?` — Help |
//! | InSession | LMB — select a unit, a repeated LMB — its command menu (with the menu open — the next unit of the cell stack), LMB on a cell — move (also onto a bridge/water platform/road and onto a landing pad), LMB on an enemy — attack; RMB — select/inspect or cancel the order modes; Enter/T — chat (packet 18), End Turn/Menu, Esc — cancel (twice — exit) |
//!
//! # Session input (M4.3)
//!
//! The menu lives in [`Screen::handle_input`], and the input inside a match — in
//! [`handle_session_input`]: it works with [`App`] (selection and orders in
//! [`crate::hud::HudState`], not in `GameState`), so selecting a unit does not
//! get into the snapshot/CRC. Orders (`38`/`08`) are assembled by
//! [`crate::hud::build_move_order`]/[`crate::hud::build_attack_order`] and put
//! into `App::hud().pending`; the session channel decides what happens next
//! (SDL/UI Stage C2, [`crate::local::SessionChannel`]): a local match applies them
//! through `apply_now` and ticks them in the same frame, a lockstep match leaves
//! them in the queue for `net::flush_hud_orders` → `submit`.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use max_assets::MissionRegistry;
use max_core::enums::Planet;
use max_core::geo::{Point as GridPoint, MAP_HEIGHT, MAP_WIDTH};
use max_core::input::{Command, Packet18Chat};
use max_core::unit::{UnitId, UnitInfo};
use max_core::universe::{Dispatcher, LocalDispatcher};
use max_core::victory::MissionCategory;
use max_net::{CreateGameParams, GameInfo, HorizonClient, CLIENT_NAME, HORIZON_PROTOCOL_VERSION};
use max_render::buffer::{PixelRect, Rgba, RgbaBuffer, BYTES_PER_PIXEL};
use max_render::text::{draw_text_gnw, draw_text_line, GnwFontId, GLYPH_HEIGHT};
use max_render::ui::{
    hit_test, layout, render_ui, Button, Label, ListBox, Point, Rect, TextBox, UiState, UiTheme,
    Widget,
};
use max_render::viewport::Viewport;

use crate::audio::{AudioPlayer, MENU_CLICK};
use crate::credits;
use crate::gamesetupmenu::{self, MissionSelectAction, MissionSelectForm};
use crate::helpmenu::{self, HelpAction, HelpPlacement, HelpSection};
use crate::hud::{self, HudButton};
use crate::intro;
use crate::local::{LocalSetup, SessionLocal};
use crate::menu;
use crate::mission::MissionStartRequest;
use crate::networkmenu;
use crate::newgame::{self, NewGameAction, TipsWindow};
use crate::panels::{self, PanelButton};
use crate::preferences::{self, Preferences, PreferencesDialog, PreferencesVariant};
use crate::pregame::PreGameFlow;
use crate::researchmenu::ResearchAction;
use crate::setup::{self, GameSetupForm, SetupTransition};
use crate::sfx::Sfx;
use crate::story::{self, StoryAction};
use crate::subtitles::SubtitleTrack;
use crate::winloss;
use crate::App;

// The `ui` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::ui::*` paths are unchanged.
mod context;
mod input_chat;
mod input_menus;
mod input_mouse;
mod input_session;
mod map_actions;
mod map_click;
mod menu_ids;
mod network;
mod network_scenario;
mod pre_game;
mod screen_input;
mod screen_render;
mod transition;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::context::CreateField;
pub use self::context::CreateForm;
pub use self::context::HorizonMenuClient;
pub use self::context::InputEvent;
pub use self::context::Key;
pub use self::context::MenuClient;
pub(crate) use self::context::PreGameInput;
pub use self::context::Screen;
pub use self::context::ScreenView;
pub use self::context::UiContext;
pub(crate) use self::input_chat::session_chat_key;
pub(crate) use self::input_chat::session_send_chat;
pub(crate) use self::input_menus::build_menu_control;
pub(crate) use self::input_menus::help_control;
pub(crate) use self::input_menus::preferences_slider_at;
pub(crate) use self::input_menus::repair_shop_control;
pub(crate) use self::input_menus::self_destruct_control;
pub(crate) use self::input_menus::session_alloc_menu_input;
pub(crate) use self::input_menus::session_build_menu_input;
pub(crate) use self::input_menus::session_build_site_input;
pub(crate) use self::input_menus::session_help_input;
pub(crate) use self::input_menus::session_help_mode_input;
pub(crate) use self::input_menus::session_preferences_input;
pub(crate) use self::input_menus::session_repair_shop_input;
pub(crate) use self::input_menus::session_reports_input;
pub(crate) use self::input_menus::session_research_menu_input;
pub(crate) use self::input_menus::session_save_confirm_input;
pub(crate) use self::input_menus::session_saveload_input;
pub(crate) use self::input_menus::session_transfer_menu_input;
pub(crate) use self::input_menus::session_unit_menu_input;
pub(crate) use self::input_menus::session_unit_stats_input;
pub(crate) use self::input_menus::session_upgrade_menu_input;
pub(crate) use self::input_menus::unit_menu_control;
pub(crate) use self::input_menus::unit_stats_control;
pub(crate) use self::input_mouse::clicks_through_unit_to_move;
pub(crate) use self::input_mouse::debug_input;
pub(crate) use self::input_mouse::popup_click_cell;
pub(crate) use self::input_mouse::push_group_dissolve;
pub(crate) use self::input_mouse::session_chrome_left_click;
pub(crate) use self::input_mouse::session_click_selected_unit;
pub(crate) use self::input_mouse::session_focus_unit;
pub(crate) use self::input_mouse::session_keyboard_zoom;
pub(crate) use self::input_mouse::session_left_click;
pub(crate) use self::input_mouse::session_mouse_wheel;
pub(crate) use self::input_mouse::session_multi_select_release;
pub(crate) use self::input_mouse::session_multi_select_track;
pub(crate) use self::input_mouse::session_panel_button;
pub(crate) use self::input_mouse::session_panel_zoom_drag;
pub(crate) use self::input_mouse::session_panel_zoom_release;
pub(crate) use self::input_mouse::session_popup_close_click;
pub(crate) use self::input_mouse::session_zoom_key;
pub use self::input_session::handle_session_input;
pub(crate) use self::map_actions::session_chrome_right_click;
pub(crate) use self::map_actions::session_right_click;
pub(crate) use self::map_actions::session_select_enemy;
pub(crate) use self::map_actions::session_show_unit_status;
pub(crate) use self::map_actions::session_stealth_click;
pub(crate) use self::map_actions::stealth_cursor_over;
pub(crate) use self::map_click::session_map_left_click;
pub(crate) use self::map_click::session_map_left_press;
pub(crate) use self::menu_build::build_create_form;
pub(crate) use self::menu_build::build_join_list;
pub(crate) use self::menu_build::build_main_menu;
pub(crate) use self::menu_build::draw_planet_picker;
pub(crate) use self::menu_ids::CREATE_BACK;
pub(crate) use self::menu_ids::CREATE_HELP;
pub(crate) use self::menu_ids::CREATE_RANDOM;
pub(crate) use self::menu_ids::CREATE_SUBMIT;
pub(crate) use self::menu_ids::JOIN_BACK;
pub(crate) use self::menu_ids::JOIN_HELP;
pub(crate) use self::menu_ids::JOIN_HIDE;
pub(crate) use self::menu_ids::JOIN_JOIN;
pub(crate) use self::menu_ids::JOIN_LIST;
pub(crate) use self::menu_ids::JOIN_REFRESH;
pub(crate) use self::menu_ids::MAIN_ACTIONS;
pub(crate) use self::menu_ids::MAIN_CREATE;
pub(crate) use self::menu_ids::MAIN_CREDITS;
pub(crate) use self::menu_ids::MAIN_INTRO;
pub(crate) use self::menu_ids::MAIN_JOIN;
pub(crate) use self::menu_ids::MAIN_LOAD;
pub(crate) use self::menu_ids::MAIN_QUIT;
pub(crate) use self::menu_ids::MAIN_SETUP;
pub use self::pre_game::startup_screen;
pub(crate) use self::session_rename::render_session;
pub(crate) use self::session_rename::session_rename_input;
pub(crate) use self::session_world::apply_pending_orders;
pub(crate) use self::session_world::apply_session_orders;
pub(crate) use self::session_world::session_client_shortcut;
pub(crate) use self::session_world::session_end_turn;
pub(crate) use self::session_world::session_find;
pub(crate) use self::session_world::session_focus_spotted_enemy;
pub(crate) use self::session_world::session_map_order_click;
pub(crate) use self::session_world::session_map_right_click;
pub(crate) use self::session_world::session_minimap_right_click;
pub(crate) use self::session_world::session_toggle_grid;
pub(crate) use self::session_world::unit_label;
pub use self::transition::SaveLoadPurpose;
pub use self::transition::SessionRequest;
pub use self::transition::Transition;

// The `ui` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::ui::*` paths are unchanged.
mod menu_build;
mod session_rename;
mod session_world;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::menu_build::create_field_rect;
pub use self::menu_build::planet_cell_at;
pub use self::menu_build::planet_cell_rect;
pub use self::menu_build::planet_from_index;
pub use self::menu_build::planet_grid_rect;
pub use self::menu_build::planet_name;
pub use self::menu_build::random_planet;
pub use self::session_rename::render_session_hd;

/// Default game name if the «Name» field is empty.
pub const DEFAULT_GAME_NAME: &str = "M.A.X. Rust game";
/// Last valid planet index (`0..=23`, like `--world`).
pub const MAX_WORLD: i64 = 23;

// ---------------------------------------------------------------------------
// Screen layout
// ---------------------------------------------------------------------------

/// Number of planets in the original (`PlanetSelectMenu` — 24, `PlanetType`).
pub const PLANET_COUNT: usize = 24;
/// Columns in the planet grid.
pub const PLANET_COLUMNS: i32 = 8;
/// Rows in the planet grid.
pub const PLANET_ROWS: i32 = 3;
/// Minimum window height at which the planet grid is shown.
pub const PLANET_GRID_MIN_HEIGHT: u32 = 320;

/// Names of the 24 planets — `_(e43b)`…`_(ba99)` from `planetselectmenu.cpp:120-122`
/// (`language.json`, en-US).
pub const PLANET_NAMES: [&str; PLANET_COUNT] = [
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

#[cfg(test)]
#[path = "ui_tests.rs"]
mod tests;
