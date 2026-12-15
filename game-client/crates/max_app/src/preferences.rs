//! `Preferences`/`Setup` dialog — a port of C++ `OptionsMenu` (P8).
//!
//! # Oracle
//!
//! * `menu.cpp:2325` `menu_preferences_window(team)` → `OptionsMenu(team,
//!   PREFSPIC).Run()` (the game panel `Preferences` button,
//!   `GameManager_MenuClickPreferencesButton`, `game_manager.cpp:3918`);
//! * `menu.cpp:2331` `menu_setup_window()` → `OptionsMenu(PLAYER_TEAM_RED,
//!   SETUPPIC).Run() (the Setup item of the main menu);
//! * `optionsmenu.hpp/.cpp` — the options table, layout and behavior;
//! * `settings.cpp` — default values and the `SETUP`/`PREFERENCES`/
//!   `OPTIONS`; `IniPreferences` (7 × `signed int`) — `save.md`.
//!
//! # Window
//!
//! Both variants are drawn by **one** `PREFSPIC` panel 400×422 (`Window(id)` in C++
//! centers it: `ulx = (640−400)/2 = 120`, `uly = (480−422)/2 = 29`).
//! Title — `GNW_TEXT_FONT_5` at (108,12) 184×17 in green (`COLOR_GREEN`), the text
//! `Setup` (`7013`) or `Preferences` (`f70f`). Buttons in the bottom row
//! (`PRFDNE_U/D` 62×23 at (215,383), `PRFCAN_U/D` 62×23 at (125,383),
//! `PRFHLP_U/D` 25×23 at (188,383)); the `Done`/`Cancel` labels — `FONT5`,
//! `Fonts_GoldColor (165,175,199)`, like `Button::SetCaption` (in the constructor
//! `Text_SetFont(GNW_TEXT_FONT_5)` comes before the buttons are created).
//!
//! # Video settings (`SETUPPIC` only)
//!
//! A **port-only** block in the free area of the `Setup` dialog (below
//! `Player Name`, above the button row): `Resolution` — a **cyclic button** over
//! the nine standard window targets of `window-resolutions.md` (`640x480`,
//! `800x600`, `1024x768`, `1280x960`, `1280x720`, `1366x768`, `1600x900`,
//! `1920x1080`, `1920x1440`; click/Space/Left/Right advances it), `Filter` — a
//! **cyclic button** over `nearest` and `linear` (the filter of the final
//! swapchain blit, `widescreen-and-filter-design.md` §F2) — and `GPU adapter` —
//! a **cyclic button** over `Auto` and the adapters SDL reported. All three rows
//! are the standard game button (`BLANK_UP/DN`, 200×29) with the running value
//! as the caption. The glow rows of `bloom-design.md` §4.2 and the anti-aliasing
//! row were removed from the dialog at the owner's request (2026-12-15); both
//! remain available through `settings.jsonc` and the CLI. The hidden `2560x1920`
//! alias is a launch-only value: it is displayed truthfully but has no button
//! position. It replaces the retired SDL window menu (`File`/`Settings`), so the
//! window chrome is gone and the game keeps exactly one place for the
//! presentation settings.
//!
//! The owner also moved the `Video` slider and its caption (`movie_level`) under
//! the `GPU adapter` button: it is a `SETUPPIC` row at [`VIDEO_SLIDER_TOP`], not a
//! presentation choice, and the `Disable Video` checkbox keeps its oracle row.
//!
//! * The rows show and set the **running** presentation (`TargetResolution` +
//!   `PresentationFilter`), the same values the driver's `apply_video`/
//!   `set_filter` handle. They are not part of `preferences.ini` and never
//!   rewrite `settings.jsonc`.
//! * At launch the value still comes from **CLI > `settings.jsonc` > default**
//!   ([`crate::settings::resolve`]); a choice in the dialog overrides the running
//!   window for the rest of the session (until the next launch).
//! * The choice is applied **at once** (`PreferencesAction::Video` →
//!   `Transition::SetVideo`): a target reopens the window at its exact `W×H`
//!   points with the target's render scale and re-resolves the wide frame, the
//!   filter switches the output layer. `Done`/`Cancel` only save/restore the
//!   `preferences.ini` values, so `Cancel` does not undo a video choice —
//!   presentation only, exactly like the removed menu.
//!
//! # Layout (`OptionsMenu::Init` plus the owner-requested `SETUPPIC` alignments)
//!
//! `window_uly` starts at 20; each section gives `+20`, each option with
//! `ulx == 25` — `+20`; a `LABEL` after drawing subtracts
//! `20 − (Text_GetHeight() + 3) = 7` (`FONT5` — 10 px). Hidden controls
//! (`IsControlVisible`) do not take a row. For `SETUPPIC` `Init` stops at
//! the `preferences` section, so the main menu shows only the `SETUP` part
//! (sound/video/autosave/network/name); for `PREFSPIC` — all sections, the debug
//! one (`invalid`) included when it is enabled (see below).
//!
//! Owner-requested `SETUPPIC` deviations (2026-12-15; `PREFSPIC` stays verbatim):
//! the `Host Port:` and `Player Name:` edit fields share the left edge of the
//! `Host Address:` field (the captions stay in the left column); the `FX` and
//! `Voice` slider grooves share the right edge of the `Music` groove; the
//! `Volume:` caption is drawn on the collapsed row, sharing the Y of the
//! `Enhanced graphics` caption; and the `Video` slider with its caption sits below
//! the `GPU adapter` button ([`VIDEO_SLIDER_TOP`]), while its row still advances
//! the oracle roll for the rows below it.
//!
//! | Section | Controls |
//! |---|---|
//! | `setup` | `Volume:` (label), `Enhanced graphics` (Setup only), Music/FX/Voice/Video volumes + `Disable…`, `Auto-Save Enabled`, `Host Address:`/`Host Port:` (Setup only), `Player Name:` |
//! | `preferences` | `Animate Effects`, `Click to Scroll`, `Double Unit Steps`, `Track Selected Unit`, `Halt movement when enemy is detected`, `Auto-Select Next Unit`, `Scroll Speed` |
//! | `options` | `Turn Time:`/`End Turn Time:` (edit int), `Play Mode: %s`, `Computer Player(s): %s`, `Game ends at %i %s.` (read-only) |
//! | `invalid` | debug only: `Disable Fire`, `Real Time`, `Red Team`/`Green Team`/`Blue Team`/`Gray Team` (edit int 0..3) |
//!
//! # Debug section (`invalid`, B6)
//!
//! `optionsmenu.hpp` keeps six controls after the `invalid` section marker:
//! `disable_fire` (`Disable Fire`, `d5fa`) and `real_time` (`Real Time`, `6a65`)
//! checkboxes plus the four team-control fields `red_team_player` (`3bda`),
//! `green_team_player` (`3bb7`), `blue_team_player` (`11a8`), `gray_team_player`
//! (`75a0`), each `0..=3` (C++ `TEAM_TYPE_NONE..TEAM_TYPE_REMOTE`). This is a
//! developer tool, not a player setting: `OptionsMenu::Init` builds it only in a
//! debug build (`#if !defined(NDEBUG)`) and only while `settings["debug"]` is set.
//! The same switch starts the list 20 px higher (`window_uly = -20`) and drops the
//! three read-only `options` labels, which is what makes the six extra rows fit
//! above the dialog buttons (`OptionsMenu::Init`).
//!
//! Effect split (rule C3 — a toggle never writes `GameState` from the UI):
//!
//! * `debug` — the gate itself: UI state, outside the snapshot;
//! * `disable_fire` — **simulation**: reaction fire off (`game.rs:357`,
//!   `unit_order::blocked_on_path_request`, `combat`), installed through
//!   `GameUniverse::set_disable_fire`;
//! * `real_time` — **simulation**: a path step does not spend `speed`
//!   (`game.rs:360`, `pathfinding`), installed through `GameUniverse::set_real_time`;
//! * `red/green/blue/gray_team_player` — **simulation**: the team-control slot
//!   (`TeamInfo::team_type`, `game_manager.cpp:3940-3943`), installed through
//!   `GameUniverse::set_team_type`.
//!
//! The values reach the match when the dialog closes (`Done`/`Cancel`), the point
//! where C++ `GameManager_MenuClickPreferencesButton` (`game_manager.cpp:3925-3943`)
//! re-reads them; the dialog is modal, so no simulation step runs while it is open
//! (for `disable_fire` C++ reads the setting live, which the modal window makes
//! indistinguishable). `debug` off — the default — installs nothing, so the
//! existing dialog behavior and the canonical digest are unchanged.
//!
//! Enabling: `debug=1` in `<save_dir>/preferences.ini` (the C++ `settings.json` in
//! `FilePathGamePref`), which the interactive launch loads before the game
//! (`App::load_preferences_from_disk`); the QA driver keeps the defaults and never
//! sees the section unless a scenario sets the setting.
//!
//! # Port-only observation switch: `no_fow`
//!
//! No control row (the `PREFSPIC` layout stays 1:1 with the oracle), a debug
//! flag instead: `--no-fow` on the command line or `no_fow=1` in
//! `preferences.ini`. It lifts the fog of war for the **presentation** — every
//! unit is drawn (`render`, `overlays`) and the minimap shows all cells and all
//! unit dots (`panels::draw_minimap`), i.e. the `GameManager_AllVisible`
//! observation mode — so the AI can be watched "in peace". Unlike
//! `AiState::all_visible` it does not touch `GameState`: the snapshot and the
//! CRC are unchanged.
//!
//! Slider: the label `Text_TextBox(ulx, uly, 185, 20)`, the `PRFSLIT` groove 57×3 at
//! `x = ulx + Text_GetWidth(caption) + 10`, `y = uly + 8`; the `PRFSLIDE` thumb
//! 14×17 at `x = track_x + value·57/range_max − 7`, `y = uly + 1`; a click on
//! the area `x + width(caption), uly, 77×20` sets
//! `value = (x − track_x)·range_max / 57` (`OptionsMenu::UpdateSlider`).
//! Checkbox — `UNCHKED`/`CHECKED` 18×17 at `(ulx, uly)`, the label at
//! `(ulx+25, uly−2) 155×24`. Field — `PREFEDIT` 60×19 (`PREFNAME` 187×17 for
//! the name) at `(ulx + width(caption) + 10, uly + (20−h)/2)`, the value centered
//! in color `0xA2`.
//!
//! # Behavior
//!
//! * Mouse: a click on a checkbox toggles the value, on a slider sets it by
//!   position, on a field starts editing; `Done`/`Cancel`/`Help`.
//! * Keyboard: `Enter` — Done, `Esc` — Cancel, `/`/`?` — Help (like
//!   `GNW_KB_KEY_SHIFT_DIVIDE`), `Tab`/`Up`/`Down` — focus, `Space` —
//!   toggle a checkbox, `Left`/`Right` — slider. In C++ there is no keyboard
//!   navigation; it was added for accessibility and does not change the look.
//!   For the input field `Enter` commits the value, `Esc` — too (like
//!   `ProcessTextEditKeyPress`: the first Esc while a field is active only
//!   leaves editing), `Backspace`/printable characters — editing.
//! * `Done` writes the values into `App::preferences`, saves them to
//!   `<save_dir>/preferences.ini` and into `SaveMeta::ini_preferences` (V70);
//!   `Cancel` restores the snapshot of the values at the moment of opening (like
//!   `last_rest_state` in C++). Changes to effects/sound are applied immediately —
//!   like `SetVolume`/`Halt*Playback` in C++.
//!
//! # What actually works (B4)
//!
//! * `Animate Effects` (`effects`) — disables frame-by-frame animations:
//!   `App::update_unit_animations` does not advance the builder frames, `ANIMATED` buildings
//!   (`RADAR`) and working factories, `render::unit_frame_index_with_animation`
//!   gets `effects = false` (the frame is static), like `settings["effects"]` in
//!   `units_manager.cpp:2857/3030` and `unitinfo.cpp:5057`;
//! * `FX Disabled` (`disable_fx`) — **SFX sound on/off**: `AudioPlayer::
//!   set_enabled(!disable_fx)`; `FX` — the `AudioPlayer::set_volume` volume
//!   (`fx_sound_level/100`), like `AUDIO_TYPE_SFX2` in C++;
//! * `Auto-Save Enabled` (`auto_save`) — `App::autosave` (slot 10);
//! * `Click to Scroll` (`click_scroll`) — `App::update_scroll` builds the offset
//!   only while the LMB is "held", otherwise scrolling goes by hover
//!   (`GameManager_SetGridOffset`, `game_manager.cpp:6351`);
//! * `Scroll Speed` (`quick_scroll`) — the camera step in screen pixels per 30 Hz
//!   frame (`GameManager_ZoomMainMapView`/`ScrollMainMapView`,
//!   `game_manager.cpp:1711/1652`);
//! * `Double Unit Steps` (`fast_movement`) — the unit sprite speed ×2
//!   (`UnitInfo::Move`: `velocity += 2`, `unitinfo.cpp:1742`);
//! * `Track Selected Unit` (`follow_unit`) — the camera centers on the selected
//!   unit when it leaves the map window (`UnitInfo::FollowUnit`,
//!   `unitinfo.cpp:3597`);
//! * `Auto-Select Next Unit` (`auto_select`) — after an order or construction
//!   completes, the next unit of the team is selected (`GameManager_AutoSelectNext`,
//!   `game_manager.cpp:1779`);
//! * `Halt movement when enemy is detected` (`enemy_halt`) — the simulation sets
//!   `UnitEventEmergencyStop` when an enemy is detected (`access.cpp:827`);
//! * `Turn Time`/`End Turn Time` (`timer`/`endturn`) — the same `settings` that
//!   `GameManager_UpdateGui` reads at the start of each turn; the match start takes
//!   them from the setup screen, `Preferences` changes them from the next turn;
//! * `Player Name` (`player_name`) — in a single game the team name
//!   (`menu.cpp:1944`); in game `PREFSPIC` edits the current team name
//!   (`menu_team_name_setting`, `optionsmenu.cpp:177/552`) — it is visible in the
//!   HUD log, on the victory screen and in the V70 save.
//!
//! # Campaign progression (`game_file_number`, `last_campaign`)
//!
//! Two `SETUP` settings of the oracle (`settings.cpp:101-105`, defaults `1`) hold
//! the campaign progression (plan M5, `campaign-missions.md`):
//!
//! * `game_file_number` — 1-based index of the mission selected last
//!   (`GameSetupMenu_Menu`, `menu.cpp:1979/2058`; the victory wrap-up writes the
//!   next mission, `menu.cpp:532`);
//! * `last_campaign` — how many campaign missions are unlocked (1-based count;
//!   `DrawMissionList` disables a row while its 0-based index is `>=` it,
//!   `gamesetupmenu.cpp:281`), raised on a win (`menu.cpp:534-536`) and clamped
//!   to the mission count when the list opens (`menu.cpp:1970-1982`).
//!
//! They are **persistent user state**, not UI flags: they live in this struct and
//! in `preferences.ini` (the port of the C++ settings file), survive a restart and
//! round-trip the file byte for byte. The simulation never sees them —
//! `snapshot_bytes`/CRC do not change. The menu layer only reads them; the
//! progression itself is applied by [`crate::campaign`] from the mission start and
//! the victory wrap-up.
//!
//! Saved but not active yet: `disable_music`/`disable_voice`/
//! `disable_movie` and the Music/Voice/Video levels (there is no music/voice/video in the
//! sound layer — D2/C3), `enhanced_graphics`, `host_address`/`host_port` (the network
//! is set by the CLI). Input differences: the window layer has no `MouseButtonUp`, so
//! the LMB "hold" for `click_scroll` — a pulse of
//! [`crate::scroll::CLICK_HOLD_SECONDS`].

use std::path::{Path, PathBuf};

use max_assets::image::{BigImage, SimpleImage};
use max_core::enums::{Opponent, PlayMode, VictoryType};
use max_core::save::IniPreferences;
use max_core::team::{TeamId, TeamKind};
use max_core::universe::Dispatcher;
use max_render::buffer::{PixelRect, RgbaBuffer};
use max_render::render_scale::PresentationFilter;
use max_render::text::{draw_text_gnw_centered, draw_text_gnw_shadowed, GnwFontId};
use max_render::window_resolution::TargetResolution;

use crate::assets::Assets;
use crate::menu::{blit_simple, draw_big_image_at, wrap_gnw_text, MenuButtonPair};
use crate::panels::UiPalette;
use crate::settings::VideoChoice;
use crate::ui::{InputEvent, Key};

// The `preferences` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::preferences::*` paths are unchanged.
mod app;
mod assets;
mod dialog_input;
mod dialog_model;
mod dialog_video;
mod draw;
mod ini;
mod keys;
mod model;
mod video;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::assets::PreferencesAssets;
pub(crate) use self::draw::layout;
pub(crate) use self::ini::parse_bool;
pub(crate) use self::ini::parse_int;
pub(crate) use self::ini::parse_team_kind;
pub(crate) use self::ini::push_bool;
pub(crate) use self::ini::team_kind_from_value;
pub(crate) use self::ini::team_kind_value;
pub(crate) use self::keys::def;
pub use self::keys::ControlKind;
pub(crate) use self::keys::Def;
pub use self::keys::PrefKey;
pub use self::keys::PreferencesVariant;
pub use self::model::Preferences;
pub use self::model::PreferencesInfo;
pub use self::video::video_adapter_rect;
pub use self::video::video_filter_rect;
pub use self::video::video_label_rect;
pub use self::video::video_option_rect;
pub use self::video::video_resolution_rect;
pub use self::video::VideoRow;

/// `PREFSPIC` panel width.
pub const WINDOW_WIDTH: i32 = 400;
/// `PREFSPIC` panel height.
pub const WINDOW_HEIGHT: i32 = 422;
/// Window position in the 640×480 frame (`Window(id)` centers the resource).
pub const WINDOW_ULX: i32 = (640 - WINDOW_WIDTH) / 2;
/// Window position in the 640×480 frame.
pub const WINDOW_ULY: i32 = (480 - WINDOW_HEIGHT) / 2;

/// Title: `Text_TextBox(..., 108, 12, 184, 17, COLOR_GREEN, true, true)`.
pub const TITLE: PixelRect = PixelRect::new(108, 12, 184, 17);
/// `Done` button (`PRFDNE_U/D`, 62×23).
pub const DONE_BUTTON: PixelRect = PixelRect::new(215, 383, 62, 23);
/// `Cancel` button (`PRFCAN_U/D`, 62×23).
pub const CANCEL_BUTTON: PixelRect = PixelRect::new(125, 383, 62, 23);
/// `Help` button (`PRFHLP_U/D`, 25×23).
pub const HELP_BUTTON: PixelRect = PixelRect::new(188, 383, 25, 23);

/// `FONT5` (`Text_SetFont(GNW_TEXT_FONT_5)` in the constructor).
const LABEL_FONT: GnwFontId = GnwFontId::Font5;
/// Label row height in `Text_TextBox` (`Text_GetHeight() + 1`).
const LINE_HEIGHT: i32 = 11;
/// Slider groove width (`PRFSLIT`, 57×3).
pub const SLIDER_SLIT_WIDTH: i32 = 57;
/// Slider area height (`Text_TextBox` 20 px).
const SLIDER_ROW_HEIGHT: i32 = 20;

/// Title `COLOR_GREEN`.
const GREEN: u8 = 0x02;
/// `Fonts_GoldColor` — labels/buttons.
const GOLD: (u8, u8, u8) = (165, 175, 199);
/// `Fonts_BrightYellowColor` — read-only values of the `options` section.
const BRIGHT_YELLOW: (u8, u8, u8) = (162, 8, 199);
/// Value color in the input field (`0xA2`).
const EDIT_TEXT: u8 = 0xA2;

/// Input field size by control key.
const EDIT_W: i32 = 60;
/// `PREFEDIT` height.
const EDIT_H: i32 = 19;
/// `PREFNAME` width.
const NAME_W: i32 = 187;
/// `PREFNAME` height.
const NAME_H: i32 = 17;

// ---------------------------------------------------------------------------
// Video rows (the free bottom area of SETUPPIC)
// ---------------------------------------------------------------------------
//
// The oracle's `SETUPPIC` ends at the `preferences` section marker, so the panel
// has an empty block below `Player Name` (row y = 213, 20 px tall) and above the
// `Done`/`Cancel`/`?` row (y = 383). The port puts the presentation settings
// there — the same values the removed SDL window menu used to switch — in the
// dialog's own row idiom: a gold caption on the left and the running value on a
// game button on the right. This is a documented port-only addition to the
// oracle layout (like the player-name field of the match setup screen); the
// in-game `PREFSPIC` fills that block with its own rows and keeps no video rows.
//
// Three rows (`Resolution`, `Filter`, `GPU adapter`), all cyclic buttons at a
// 32 px step: every row is the standard 200×29 game button (`BLANK_UP/DN`), so
// the last button ends at `250 + 2·32 + 29 = 343 < 383`. The relocated `Video`
// slider row is at `250 + 3·32 = 346`, 20 px tall, and ends at `366 < 383`. The
// earlier hint lines of the video rows are gone — their content lives in the
// comments of `settings.jsonc`. The three `Glow*` rows of `bloom-design.md` §4.2
// and the anti-aliasing row were removed from the dialog at the owner's request
// (2026-12-15); the glow and the anti-aliasing stay available through the
// settings file and the CLI.

/// Top of the first video row (the free block of `SETUPPIC`).
pub const VIDEO_TOP: i32 = 250;
/// Vertical step between the video rows.
pub const VIDEO_ROW_STEP: i32 = 32;
/// Width of the standard game button of every video row (`BLANK_UP/DN`).
pub const VIDEO_BUTTON_WIDTH: i32 = 200;
/// Height of the standard game button of every video row (`BLANK_UP/DN`).
pub const VIDEO_BUTTON_HEIGHT: i32 = 29;
/// Left edge of a video caption (`ulx == 25`, like the C++ rows).
pub const VIDEO_LABEL_X: i32 = 25;
/// Left edge of the video controls (right of the captions).
pub const VIDEO_OPTIONS_X: i32 = 130;
/// Top of the relocated `Video` slider row, below the `GPU adapter` button.
///
/// The owner asked for the `Video` slider and its caption to move under the
/// `GPU adapter` button of `SETUPPIC`; it keeps the 32 px step of the video block
/// and fits above the `Done`/`Cancel` row.
pub const VIDEO_SLIDER_TOP: i32 = VIDEO_TOP + VideoRow::ALL.len() as i32 * VIDEO_ROW_STEP;

/// The nine standard window targets, in dialog order (`window-resolutions.md`).
///
/// The hidden `2560x1920` alias is **not** in this list: the `Resolution` button
/// is a cyclic button over the nine positions, so the alias is only reachable
/// from the CLI/`settings.jsonc` (a window launched there shows its caption but
/// no button position is marked).
pub const VIDEO_RESOLUTIONS: [TargetResolution; 9] = TargetResolution::ALL;
/// The two filters of the `Filter` row, in dialog order
/// (`widescreen-and-filter-design.md` §F2).
pub const VIDEO_FILTERS: [PresentationFilter; 2] = PresentationFilter::ALL;

/// Caption of the `Auto` position of the GPU adapter row.
pub const VIDEO_ADAPTER_AUTO: &str = "Auto";

/// Verbatim `OptionsMenu::options_menu_buttons` table (36 rows).
const DEFS: [Def; 36] = [
    def(PrefKey::SectionSetup, ControlKind::Section, "", 0),
    def(PrefKey::MusicVolumeLabel, ControlKind::Label, "Volume:", 25),
    def(
        PrefKey::EnhancedGraphics,
        ControlKind::Checkbox,
        "Enhanced graphics (requires 16MB)",
        210,
    ),
    def(PrefKey::MusicLevel, ControlKind::Slider, "Music", 25),
    def(
        PrefKey::DisableMusic,
        ControlKind::Checkbox,
        "Disable Music",
        210,
    ),
    def(PrefKey::FxSoundLevel, ControlKind::Slider, "FX", 25),
    def(
        PrefKey::DisableFx,
        ControlKind::Checkbox,
        "FX Disabled",
        210,
    ),
    def(PrefKey::VoiceLevel, ControlKind::Slider, "Voice", 25),
    def(
        PrefKey::DisableVoice,
        ControlKind::Checkbox,
        "Voice Disabled",
        210,
    ),
    def(PrefKey::MovieLevel, ControlKind::Slider, "Video", 25),
    def(
        PrefKey::DisableMovie,
        ControlKind::Checkbox,
        "Disable Video",
        210,
    ),
    def(
        PrefKey::AutoSave,
        ControlKind::Checkbox,
        "Auto-Save Enabled",
        25,
    ),
    def(
        PrefKey::HostAddress,
        ControlKind::EditStr,
        "Host Address:",
        25,
    ),
    def(PrefKey::HostPort, ControlKind::EditInt, "Host Port:", 25),
    def(
        PrefKey::PlayerName,
        ControlKind::EditStr,
        "Player Name:",
        25,
    ),
    def(PrefKey::SectionPreferences, ControlKind::Section, "", 0),
    def(
        PrefKey::Effects,
        ControlKind::Checkbox,
        "Animate Effects",
        25,
    ),
    def(
        PrefKey::ClickScroll,
        ControlKind::Checkbox,
        "Click to Scroll",
        210,
    ),
    def(
        PrefKey::FastMovement,
        ControlKind::Checkbox,
        "Double Unit Steps",
        25,
    ),
    def(
        PrefKey::FollowUnit,
        ControlKind::Checkbox,
        "Track Selected Unit",
        210,
    ),
    def(
        PrefKey::EnemyHalt,
        ControlKind::Checkbox,
        "Halt movement when enemy is detected",
        25,
    ),
    def(
        PrefKey::AutoSelect,
        ControlKind::Checkbox,
        "Auto-Select Next Unit",
        210,
    ),
    def(
        PrefKey::QuickScroll,
        ControlKind::Slider,
        "Scroll Speed",
        25,
    ),
    def(PrefKey::SectionOptions, ControlKind::Section, "", 0),
    def(PrefKey::TurnTimer, ControlKind::EditInt, "Turn Time:", 25),
    def(
        PrefKey::EndTurn,
        ControlKind::EditInt,
        "End Turn Time:",
        210,
    ),
    def(
        PrefKey::PlayModeLabel,
        ControlKind::Label,
        "Play Mode: %s",
        25,
    ),
    def(
        PrefKey::OpponentLabel,
        ControlKind::Label,
        "Computer Player(s): %s",
        25,
    ),
    def(
        PrefKey::VictoryLabel,
        ControlKind::Label,
        "Game ends at %i %s.",
        25,
    ),
    def(PrefKey::SectionInvalid, ControlKind::Section, "", 0),
    // Debug section (`invalid`, `options_menu_buttons` 30..35). Built only in a
    // debug build with `settings["debug"]` set (`OptionsMenu::Init`): two checkboxes
    // and the four team-control fields, captions `d5fa`, `6a65`, `3bda`, `3bb7`,
    // `11a8`, `75a0`.
    def(
        PrefKey::DisableFire,
        ControlKind::Checkbox,
        "Disable Fire",
        25,
    ),
    def(PrefKey::RealTime, ControlKind::Checkbox, "Real Time", 210),
    def(PrefKey::RedTeamPlayer, ControlKind::EditInt, "Red Team", 25),
    def(
        PrefKey::GreenTeamPlayer,
        ControlKind::EditInt,
        "Green Team",
        210,
    ),
    def(
        PrefKey::BlueTeamPlayer,
        ControlKind::EditInt,
        "Blue Team",
        25,
    ),
    def(
        PrefKey::GrayTeamPlayer,
        ControlKind::EditInt,
        "Gray Team",
        210,
    ),
];

/// `PLAYER_TEAM_MAX - 1` — the four playing teams the debug section can re-assign.
pub const DEBUG_TEAM_COUNT: usize = 4;

/// One dialog row (coordinates are local, inside `PREFSPIC`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Setting key.
    pub key: PrefKey,
    /// Control type.
    pub kind: ControlKind,
    /// Label (with `%s` for read-only labels).
    pub caption: String,
    /// Local `x` of the control (`options_menu_buttons[i].ulx`).
    pub x: i32,
    /// Local `y` of the control (`window_uly`).
    pub y: i32,
    /// Label rectangle (`Text_TextBox`).
    pub label: PixelRect,
    /// Click/control rectangle.
    pub rect: PixelRect,
    /// Slider groove (`PRFSLIT`), if this is a slider.
    pub slider: Option<PixelRect>,
    /// Input field (`PREFEDIT`/`PREFNAME`), if this is an edit.
    pub field: Option<PixelRect>,
}

/// Dialog action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreferencesAction {
    /// Nothing changed.
    None,
    /// The value changed: apply to `App::preferences` immediately (effects/sound).
    Changed,
    /// `Done`/`Enter`: save.
    Done,
    /// `Cancel`/`Esc`: restore the values at the moment of opening.
    Cancel,
    /// `?`: help window.
    Help,
    /// A video row was chosen: apply it to the running presentation at once
    /// (the same `RenderScale`/`AaMode` the driver already knows; the choice is
    /// written to `settings.jsonc`, `Cancel` does not revert it).
    Video(VideoChoice),
    /// The `GPU adapter` row was chosen: the adapter name of the AA device, or
    /// `None` for `Auto` (SDL's default). The driver recreates the GPU device on
    /// that adapter and writes `display.gpu_adapter` to `settings.jsonc`.
    GpuAdapter(Option<String>),
}

/// The debug section is compiled into debug builds only — C++ `#if !defined(NDEBUG)`.
///
/// A release build has no debug controls at all, exactly like the C++ release build,
/// so `settings["debug"]` cannot open a developer switch in a shipped client.
pub const DEBUG_SECTION_BUILT: bool = cfg!(debug_assertions);

/// Whether the `invalid` debug section is part of the dialog.
///
/// Mirrors `OptionsMenu::Init`: the section needs a debug build
/// ([`DEBUG_SECTION_BUILT`]) and `ResourceManager_GetSettings()->GetNumericValue("debug")`.
/// The gate is UI state — it only decides whether the six controls are laid out and
/// installed, it never reaches the simulation or the canonical digest.
pub fn debug_section_enabled(preferences: &Preferences) -> bool {
    DEBUG_SECTION_BUILT && preferences.debug
}

/// Open `Preferences` dialog with an editable copy of the values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreferencesDialog {
    /// `SETUPPIC` or `PREFSPIC`.
    variant: PreferencesVariant,
    /// The `invalid` debug section is laid out (`settings["debug"]`, debug build).
    debug: bool,
    /// Editable values.
    pub draft: Preferences,
    /// Snapshot for `Cancel`.
    pub initial: Preferences,
    /// Values of the read-only labels.
    pub info: PreferencesInfo,
    /// Video rows of `SETUPPIC`: the presentation the window currently runs.
    /// Seeded by the driver ([`Self::with_video`]) and updated on every choice;
    /// `Cancel` does not revert it (presentation only).
    pub video: VideoChoice,
    /// Vulkan adapters SDL reported (`presentation.probe_gpu_adapters`), in
    /// dialog order. Empty — no probe (Vulkan unavailable, or the device path is
    /// not built): the row shows `Auto` only.
    adapters: Vec<String>,
    /// The adapter of the AA device the row shows: a reported name, or `None`
    /// for `Auto`. Presentation only, like [`Self::video`].
    adapter: Option<String>,
    rows: Vec<Row>,
    /// Index of the focused row (keyboard).
    pub focus: Option<usize>,
    /// Index of the row being edited.
    editing: Option<usize>,
    /// Edit buffer (`char text_buffer[64]`).
    edit_buffer: String,
    /// Original value of the edited row.
    edit_initial: String,
}

impl PreferencesDialog {}

// ---------------------------------------------------------------------------
// Integration with the application
// ---------------------------------------------------------------------------

/// `PathBuf` for `Cargo.toml`/tests: the settings file path next to the saves.
pub fn preferences_path_for(save_dir: &Path) -> PathBuf {
    save_dir.join("preferences.ini")
}

#[cfg(test)]
#[path = "preferences_tests.rs"]
mod tests;
