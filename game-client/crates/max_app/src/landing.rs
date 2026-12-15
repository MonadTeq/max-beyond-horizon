//! Landing point selection phase — a port of `GameManager_SelectSite`
//! (`game_manager.cpp:1324`, state `GAME_STATE_7_SITE_SELECT`).
//!
//! # What the original does
//!
//! After mobilization (if the team had credits) C++ opens the map in
//! the `GAME_STATE_7_SITE_SELECT` state at zoom 4: the whole 112×112 cell map
//! occupies the `448×448` map area (4 px per cell). The player moves the cursor and
//! confirms the point; `GameManager_IsValidStartingPosition` requires that
//! the 4×4 cells around it (`x-1 … x+2`) be **exactly land**. Esc cancels the start
//! (`GAME_STATE_14_EXIT_SITE_SELECT`).
//!
//! # What is drawn on the map (C++)
//!
//! * `GameManager_RenderMap` (`game_manager.cpp:1096`) in
//!   `GAME_STATE_7_SITE_SELECT`: `DrawMap_RenderMapTiles` → real `.WRL` tiles
//!   via `Gfx_DecodeMapTile` (`gfx.cpp:125`) — the 64×64 pixels of a tile
//!   are reduced to 4×4 screen pixels (zoom 4). The grid is off by default
//!   (`GameManager_DisplayButtonGrid = false`), so there are no cell lines.
//! * The left panel is **covered**: `MenuLandingSequence::Init` loads the blank
//!   `PANELTOP`/`PANELBTM` plates over the panel windows
//!   (`menulandingsequence.cpp:60-97`) and they are uncovered only when the match
//!   starts (`OpenPanel`, `game_manager.cpp:1907`).
//! * The temporary `MASTER` site marker: `GameManager_SelectSite` spawns it and
//!   makes it the `GameManager_SelectedUnit` (`game_manager.cpp:1366-1398`), so
//!   the chosen cell carries the selection frame. `MASTER` has no body sprite in
//!   the game data, so the port draws the team marker of that type inside the
//!   frame ([`LandingScreen::draw_site_marker`]). The port shows the marker and
//!   the proximity bands only after the player has chosen a point
//!   ([`LandingScreen::site_selected`]): the default `START_POSITIONS` cell is
//!   only the initial cursor position, not a selected landing site.
//! * `GameManager_DrawUnitSelector` is the blinking 3×3 corner frame around the
//!   selected cell. The scan/range rings are drawn too: the gate
//!   `GameManager_RenderScanRangeIndicators` tests `GetOrderState()`, not
//!   `GetOrder()` (`game_manager.cpp:936-941`); the temporary `MASTER` is
//!   constructed in `ORDER_STATE_EXECUTING_ORDER` (`unitinfo.cpp:202`) and
//!   `SetOrder(ORDER_IDLE)` changes only the order, so its rings render during
//!   the site select.
//! * The message — `MessageManager_DrawMessage` (`_(dfe1)` =
//!   "Select starting location."): a window in the top-left corner of the map area
//!   (`+0,+10`), the background is a darkening of the map pixels by palette
//!   (`ResourceManager_DarkeningColorIndexTable`), one `Font5` line with an outline.
//! * The validity of the point is conveyed **by the mouse cursor**
//!   (`GameManager_GetWindowCursor`): `CURSOR_UNIT_GO` over a valid cell,
//!   `CURSOR_UNIT_NO_GO` over an invalid one, `CURSOR_HAND` outside the map. There is no separate
//!   green/red frame in the original.
//!
//! # What is ported
//!
//! * Real `.WRL` tiles ([`max_render::terrain::TerrainAtlas`]) with the exact
//!   `Gfx_DecodeMapTile` sampling ([`TerrainAtlas::render_tile_cpp_into`]).
//! * The covered left panel: the same two blank plates the in-game cover uses.
//! * The `MASTER` site marker and its selection frame at the chosen cell.
//! * The two proximity bands around the chosen cell —
//!   `GameManager_DrawProximityZones` (`game_manager.cpp:8209-8244`): a red RANGE
//!   ring of radius `exclude_range` (3) and a yellow SCAN ring of radius
//!   `proximity_range` (14), each at `n × 64` world pixels, drawn as the
//!   `Gfx_RenderCircle` midpoint outline ([`LandingScreen::draw_proximity_zones`]).
//!   The rings expand one cell per 42 ms tick ([`RingExpansion`]).
//! * The C++ message window (one line, palette darkening).
//! * The cursor `CURSOR_UNIT_GO`/`NO_GO`/`HAND` — in the interactive window the SDL
//!   layer sets the single hardware cursor (`update_window_cursor`), while the
//!   headless QA frames get the software copy (`Cursor_RenderToBuffer` in
//!   `screendump.cpp`) through `draw_stage_with_cursor`.
//! * The point check — [`max_core::setup::is_valid_starting_position`]
//!   (`GameManager_IsValidStartingPosition`): 4×4 around the selected cell.
//! * `Enter`/`Done` — confirm, `Esc`/`Cancel` — cancel.
//! * The arrows move the point by one cell.
//!
//! # Differences from C++ (deliberate)
//!
//! * A valid click confirms the point after the ring expansion
//!   (`GameManager_DrawProximityZones`); the QA `landing grid` moves the point
//!   without a click, to take a shot.
//! * The `Cancel`/`Done` buttons of the bottom row are removed — they are not in C++.
//! * `GameManager_HandleProximityOverlaps`/`GameManager_CheckLandingZones` (the
//!   overlap negotiation between human teams) are not ported. The oracle draws the
//!   proximity bands only while a proximity alert is active
//!   (`game_manager.cpp:1396-1399`); the port draws the same two bands on every
//!   site select, because they are the landing-zone distance markers the owner
//!   asked to restore, and there is no alert state to gate them yet.
//! * If there is no `.WRL` data (headless tests), the map is drawn in a simplified way
//!   with [`TileStyle`] colors — the only remaining fallback.

use max_assets::CursorSet;
use max_core::enums::Surface;
use max_core::geo::{Point, MAP_HEIGHT, MAP_WIDTH};
use max_core::map::SurfaceMap;
use max_core::setup::{find_valid_starting_position, is_valid_starting_position};
use max_core::team::TeamId;
use max_render::buffer::{PixelRect, Rgba, RgbaBuffer};
use max_render::layout::{MAIN_MAP, WINDOW_HEIGHT, WINDOW_WIDTH};
use max_render::map_render::TileStyle;
use max_render::terrain::TerrainAtlas;
use max_render::text::{draw_text_gnw, draw_text_gnw_shadowed, GnwFontId};

use crate::menu::MenuAssets;
use crate::overlays::{draw_circle_in, COLOR_RED, COLOR_YELLOW};
use crate::ring_anim::RingExpansion;

/// Cell size on the point-selection screen — zoom 4 of the original
/// (`GameManager_UpdateMainMapView(MAP_VIEW_ZOOM, 4, …)`).
pub const LANDING_CELL: i32 = 4;

/// Map area on the screen: 112 × 4 = 448 — exactly `MAIN_MAP`.
pub const LANDING_AREA: PixelRect = MAIN_MAP;

/// `proximity_range` (`settings.cpp:43`): the SCAN radius of the landing-zone
/// warning band, in map cells.
pub const PROXIMITY_RANGE: i32 = 14;
/// `exclude_range` (`settings.cpp:42`): the RANGE radius of the hard landing-site
/// exclusion band, in map cells.
pub const EXCLUDE_RANGE: i32 = 3;

/// Vertical offset of the message window from the top of the map area (`offset_y = 10`
/// in `MessageManager_DrawMessage`).
pub const MESSAGE_TOP_OFFSET: i32 = 10;
/// Horizontal offset of the text in the message window (10).
pub const MESSAGE_TEXT_LEFT: i32 = 10;
/// Vertical offset of the text in the message window (10).
pub const MESSAGE_TEXT_TOP: i32 = 10;
/// Height of the `Text_GetHeight()` line for `Font5` (10).
pub const MESSAGE_LINE_HEIGHT: i32 = 10;
/// Initial height of the message window (`MessageManager_MessageBox_Height = 20`).
pub const MESSAGE_BASE_HEIGHT: i32 = 20;
/// Text color of the message window (`GNW_TEXT_OUTLINE | 0xFF`).
pub const MESSAGE_TEXT_COLOR: u8 = 0xFF;

/// The C++ message text (`_(dfe1)` in `GameManager_SelectSite`).
pub const MESSAGE_TEXT: &str = "Select starting location.";

/// The network wait message (`_(6da5)` in `Remote_SiteSelectMenu`, `remote.cpp:1677`).
///
/// The oracle draws this box over the confirmed selection while the remote teams'
/// `TeamMissionSupplies` (packet 12) are still missing. The port keeps the landing
/// screen visible in that state and draws the same two lines over it
/// ([`LandingScreen::draw_wait_message`]).
pub const WAITING_TEXT: [&str; 2] = [
    "Waiting for remote player",
    "to select starting location...",
];

/// Result of input on the landing screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LandingAction {
    /// Nothing happened.
    None,
    /// The point was chosen and confirmed.
    Confirm,
    /// A valid point was clicked: confirm it after the ring expansion.
    Expanding,
    /// The player cancelled the choice.
    Cancel,
}

/// Landing point selection screen of one team.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LandingScreen {
    /// Whose landing.
    pub team: TeamId,
    /// Planet `0..=23` (for the caption).
    pub world: i64,
    /// Map surface.
    pub surface: SurfaceMap,
    /// Real `.WRL` tiles (if the planet data is loaded).
    pub terrain: Option<TerrainAtlas>,
    /// Current point under the cursor (`starting_position`).
    pub cursor: Point,
    /// Whether the player has chosen a point (`click`, arrow step, confirm or
    /// the scripted `landing grid`). The `MASTER` site marker and the proximity
    /// bands are drawn only from that moment on: the initial `START_POSITIONS`
    /// cell is the default cursor position, not a selected site.
    pub site_selected: bool,
    /// Status line.
    pub status: String,
    /// Proximity ring expansion clock (`GameManager_DrawProximityZones`); frame-only.
    ring_expansion: RingExpansion,
}

impl LandingScreen {
    /// Screen with the cursor at the team's starting point (`START_POSITIONS`).
    ///
    /// If the point is invalid, [`find_valid_starting_position`] moves it in
    /// a spiral — exactly as C++ does when initializing a mission.
    pub fn new(team: TeamId, world: i64, surface: SurfaceMap) -> Self {
        Self::new_with_terrain(team, world, surface, None)
    }

    /// The same, but with a ready `.WRL` tile atlas for real rendering.
    pub fn new_with_terrain(
        team: TeamId,
        world: i64,
        surface: SurfaceMap,
        terrain: Option<TerrainAtlas>,
    ) -> Self {
        let mut cursor = crate::local::START_POSITIONS[usize::from(team.0) % 4];
        find_valid_starting_position(&surface, &mut cursor);

        Self {
            team,
            world,
            surface,
            terrain,
            cursor,
            site_selected: false,
            status: String::new(),
            ring_expansion: RingExpansion::new(),
        }
    }

    /// Starts (or restarts) the proximity ring expansion — the oracle's
    /// `GameManager_DrawProximityZones` on a site selection.
    pub fn start_ring_expansion(&mut self) {
        self.ring_expansion.start();
    }

    /// Advances the expansion by the real frame time; `dt = 0` keeps the settled
    /// picture ([`RingExpansion::advance`]).
    pub fn advance_ring_expansion(&mut self, dt: f32) -> Option<u32> {
        self.ring_expansion.advance(dt)
    }

    /// Whether the expansion still runs.
    pub fn ring_expansion_running(&self) -> bool {
        self.ring_expansion.is_running()
    }

    /// Path to the planet `.WRL` (`None` — no name/file).
    fn world_path(world: i64, world_dir: &std::path::Path) -> Option<std::path::PathBuf> {
        let index = usize::try_from(world.clamp(0, 23)).ok()?;
        let name = crate::assets::WORLD_ASSETS.get(index)?;
        let path = world_dir.join(format!("{name}.WRL"));

        path.is_file().then_some(path)
    }

    /// Loads the planet surface from `world_dir` (`*.WRL`).
    ///
    /// `None` — no planet data; the UI then skips the point-selection phase and
    /// keeps the standard starting position.
    pub fn load_surface(world: i64, world_dir: &std::path::Path) -> Option<SurfaceMap> {
        let path = Self::world_path(world, world_dir)?;
        let map = max_assets::wrl::WrlMap::open(path).ok()?;

        Some(map.surface_map())
    }

    /// Loads the real planet tiles (`WRL` → [`TerrainAtlas`]).
    pub fn load_terrain(world: i64, world_dir: &std::path::Path) -> Option<TerrainAtlas> {
        let path = Self::world_path(world, world_dir)?;
        let map = max_assets::wrl::WrlMap::open(path).ok()?;

        Some(TerrainAtlas::from_wrl(&map))
    }

    /// Loads the surface and real tiles from one `*.WRL` parse.
    pub fn load_parts(
        world: i64,
        world_dir: &std::path::Path,
    ) -> Option<(SurfaceMap, TerrainAtlas)> {
        let path = Self::world_path(world, world_dir)?;
        let map = max_assets::wrl::WrlMap::open(path).ok()?;

        Some((map.surface_map(), TerrainAtlas::from_wrl(&map)))
    }

    /// Loads the surface and tiles from one `*.WRL` parse and creates the screen.
    ///
    /// `None` — no planet data; the UI then shows an honest error.
    pub fn load(team: TeamId, world: i64, world_dir: &std::path::Path) -> Option<Self> {
        let (surface, terrain) = Self::load_parts(world, world_dir)?;

        Some(Self::new_with_terrain(team, world, surface, Some(terrain)))
    }

    /// Whether the current point is valid (`GameManager_IsValidStartingPosition`).
    pub fn cursor_valid(&self) -> bool {
        is_valid_starting_position(
            &self.surface,
            i32::from(self.cursor.x),
            i32::from(self.cursor.y),
        )
    }

    /// Whether an arbitrary cell is valid.
    pub fn is_valid_at(&self, grid: Point) -> bool {
        is_valid_starting_position(&self.surface, i32::from(grid.x), i32::from(grid.y))
    }

    /// Moves the cursor (clamped to the map).
    ///
    /// A keyboard move chooses a candidate point too, so it counts as a
    /// selection and the site marker becomes visible.
    pub fn step(&mut self, dx: i32, dy: i32) {
        self.cursor.x = (i32::from(self.cursor.x) + dx).clamp(1, i32::from(MAP_WIDTH) - 4) as i16;
        self.cursor.y = (i32::from(self.cursor.y) + dy).clamp(1, i32::from(MAP_HEIGHT) - 4) as i16;
        self.site_selected = true;
        self.status.clear();
        self.start_ring_expansion();
    }

    /// Converts a frame point into a map cell ([`LANDING_AREA`] area).
    pub fn screen_to_grid(x: i32, y: i32) -> Option<Point> {
        if !LANDING_AREA.contains(x, y) {
            return None;
        }

        Some(Point::new(
            ((x - LANDING_AREA.ulx) / LANDING_CELL) as i16,
            ((y - LANDING_AREA.uly) / LANDING_CELL) as i16,
        ))
    }

    /// Handling of a click on the map.
    ///
    /// Like C++ (`game_manager.cpp:6718-6727`): a click on a valid cell returns
    /// [`LandingAction::Expanding`]; an invalid one only moves the point and writes
    /// the status (`CURSOR_UNIT_NO_GO`). Clicks outside the map area are ignored.
    pub fn click(&mut self, x: i32, y: i32) -> LandingAction {
        let Some(point) = Self::screen_to_grid(x, y) else {
            return LandingAction::None;
        };

        self.cursor = point;
        self.site_selected = true;
        self.start_ring_expansion();

        if self.cursor_valid() {
            self.status = format!("Landing site: {},{}", self.cursor.x + 1, self.cursor.y + 1);
            LandingAction::Expanding
        } else {
            self.status = "Invalid landing site: need 4x4 land".to_string();
            LandingAction::None
        }
    }

    /// Confirmation of the current point (`Enter`/`Done`).
    pub fn confirm(&mut self) -> LandingAction {
        if self.cursor_valid() {
            self.site_selected = true;
            self.status = format!("Landing site: {},{}", self.cursor.x + 1, self.cursor.y + 1);
            LandingAction::Confirm
        } else {
            self.status = "Invalid landing site: need 4x4 land".to_string();
            LandingAction::None
        }
    }

    /// Frame drawing: `.WRL` tiles, C++ markers, message window.
    pub fn draw(
        &self,
        frame: &mut RgbaBuffer,
        menu: &MenuAssets,
        cursors: Option<&CursorSet>,
        chrome: Option<&crate::chrome::Chrome>,
        status: &str,
        mouse: Option<(i32, i32)>,
    ) -> u32 {
        // System window palette: 64…159 come from `.WRL`
        // (`World::Load`), the rest — from the menu palette (`MAINPIC`).
        let palette = self.palette(menu);
        let palette = &palette;
        let mut painted = 0;

        frame.fill_rect(
            PixelRect::new(0, 0, WINDOW_WIDTH, WINDOW_HEIGHT),
            Rgba::rgb(12, 12, 14),
        );

        if let Some(chrome) = chrome.filter(|chrome| chrome.is_ready()) {
            painted += chrome.draw(frame);
            // The site select runs with the left panel covered: the oracle loads
            // the two blank plates `PANELTOP`/`PANELBTM` over the panel windows
            // (`MenuLandingSequence::Init`, `menulandingsequence.cpp:60-97`) and
            // opens the panel only when the match starts (`OpenPanel`,
            // `game_manager.cpp:1907`).
            painted += self.draw_panel_cover(frame, chrome);
        }

        painted += self.draw_map(frame);

        // The default `START_POSITIONS` cell is only the initial cursor
        // position: the site marker and the proximity bands around it appear
        // only after the player chooses a point (a map click, an arrow step, a
        // valid confirmation or the scripted `landing grid`).
        painted += self.draw_site_selection(frame, palette, chrome);

        // `MessageManager_DrawMessage` is the last element over the map in
        // normal point selection (`MASTER` renders its scan/range rings through
        // `GameManager_RenderScanRangeIndicators`, `game_manager.cpp:936-941`).
        painted += self.draw_message(frame, palette);

        // C++ cursor (`Cursor_RenderToBuffer` in `screendump.cpp`): only a
        // headless capture draws it into the frame. The interactive window
        // passes `cursors = None` and shows the single SDL hardware cursor, so
        // the two cursors are never visible at once.
        if let (Some(cursors), Some((x, y))) = (cursors, mouse) {
            painted += self.draw_cursor(frame, cursors, palette, x, y);
        }

        // Status line in the bottom panel (our chrome; in C++ — coordinates/log).
        // Port-only diagnostics (`MAIN_STATUS`-like text): drawn only with the
        // explicit `--debug-text` switch.
        if crate::debug_text::enabled() {
            let team = crate::hotseat::team_display_name(self.team);
            let line = if status.is_empty() {
                self.status.as_str()
            } else {
                status
            };
            let text = if line.is_empty() {
                format!("{team}: select landing site")
            } else {
                line.chars().take(26).collect()
            };

            draw_text_gnw(
                frame,
                11,
                424,
                GnwFontId::Font5.font(),
                &text,
                palette.rgba(crate::setup::GREEN),
            );
        }

        painted
    }

    /// Map: real `.WRL` tiles or (without data) `TileStyle`.
    fn draw_map(&self, frame: &mut RgbaBuffer) -> u32 {
        match &self.terrain {
            Some(terrain) if !terrain.is_empty() => draw_terrain(frame, terrain),
            _ => self.draw_flat_map(frame),
        }
    }

    /// The two blank plates over the left panel — the covered interface of the
    /// site select (`MenuLandingSequence::Init`, `menulandingsequence.cpp:60-97`).
    ///
    /// They are blitted at offset `0` (the closed position, `AnimateStep(0)`), so
    /// the panel area shows plain metal instead of the `FRAMEPIC` buttons,
    /// portrait and minimap. The plates use the window palette of `FRAMEPIC`,
    /// exactly like the in-game cover ([`crate::render::App::draw_panel_cover`]).
    fn draw_panel_cover(&self, frame: &mut RgbaBuffer, chrome: &crate::chrome::Chrome) -> u32 {
        let (Some(top), Some(bottom)) = (chrome.panel_top.as_ref(), chrome.panel_bottom.as_ref())
        else {
            return 0;
        };
        let palette = crate::panels::UiPalette::from_big_image(&chrome.frame);

        crate::panels::draw_panel_cover(frame, &palette, top, bottom, 0)
    }

    /// The landing proximity bands — `GameManager_DrawProximityZones`
    /// (`game_manager.cpp:8209-8244`).
    ///
    /// The oracle loops `proximity_range = 1 .. ini_proximity_range` and sets the
    /// temporary `MASTER` attributes to `ATTRIB_SCAN = proximity_range` and
    /// `ATTRIB_RANGE = min(proximity_range, ini_exclude_range)`, drawing the
    /// current radii on every iteration, so the settled picture is two concentric
    /// circles around the chosen cell:
    ///
    /// * the red RANGE ring of radius `exclude_range` (3 cells) — the hard ban
    ///   band (`COLOR_RED`, `GameManager_RenderScanRangeIndicators:947-954`);
    /// * the yellow SCAN ring of radius `proximity_range` (14 cells) — the warning
    ///   band (`COLOR_YELLOW`, `:956-958`).
    ///
    /// While [`RingExpansion`] reports a step, the rings use `min(step, radius)`
    /// cells; `dt = 0` keeps the settled radii.
    ///
    /// `GameManager_DrawCircle` multiplies the cell radius by `GFX_MAP_TILE_SIZE`
    /// (64) and scales it to the site-select zoom 4, i.e. `n × 4` screen pixels,
    /// plus one pixel for `COLOR_YELLOW` (`:7065-7070`). The site marker center is
    /// the sprite center of the `MASTER`: `grid × 64 + 32` world pixels, or
    /// `grid × 4 + 2` screen pixels at zoom 4. The port clips to the map window,
    /// as `Gfx_RenderCircle` does.
    ///
    /// Port difference: the oracle draws the bands only while a proximity alert is
    /// active (`game_manager.cpp:1396-1399`); the port shows them for every site
    /// select (see the module documentation).
    fn draw_proximity_zones(
        &self,
        frame: &mut RgbaBuffer,
        palette: &crate::panels::UiPalette,
    ) -> u32 {
        let half = LANDING_CELL / 2;
        let cx = LANDING_AREA.ulx + i32::from(self.cursor.x) * LANDING_CELL + half;
        let cy = LANDING_AREA.uly + i32::from(self.cursor.y) * LANDING_CELL + half;
        let zoom = LANDING_CELL;
        let (range_radius, scan_radius) = match self.ring_expansion.step() {
            Some(step) => (
                step.min(EXCLUDE_RANGE as u32) as i32,
                step.min(PROXIMITY_RANGE as u32) as i32,
            ),
            None => (EXCLUDE_RANGE, PROXIMITY_RANGE),
        };
        let mut painted = 0;

        // `GameManager_DrawCircle(unit, …, ATTRIB_RANGE, COLOR_RED)`.
        painted += draw_circle_in(
            frame,
            cx,
            cy,
            range_radius * zoom,
            palette.rgba(COLOR_RED),
            LANDING_AREA,
        );
        // `GameManager_DrawCircle(unit, …, ATTRIB_SCAN, COLOR_YELLOW)`, where the
        // yellow circle gets the oracle's `++scaled_radius`.
        painted += draw_circle_in(
            frame,
            cx,
            cy,
            scan_radius * zoom + 1,
            palette.rgba(COLOR_YELLOW),
            LANDING_AREA,
        );

        painted
    }

    /// The visible site selection: the proximity bands and the `MASTER` marker.
    ///
    /// Nothing is painted until the player has chosen a point
    /// ([`Self::site_selected`]); the default cursor position alone is not a
    /// selection.
    fn draw_site_selection(
        &self,
        frame: &mut RgbaBuffer,
        palette: &crate::panels::UiPalette,
        chrome: Option<&crate::chrome::Chrome>,
    ) -> u32 {
        if !self.site_selected {
            return 0;
        }

        // `GameManager_DrawProximityZones` of the site select: the two
        // concentric distance bands around the chosen cell, under the marker.
        let mut painted = self.draw_proximity_zones(frame, palette);

        // The temporary `MASTER` site marker over the chosen cell
        // (`GameManager_SelectSite`, `game_manager.cpp:1366-1398`).
        if let Some(chrome) = chrome.filter(|chrome| chrome.is_ready()) {
            painted += self.draw_site_marker(frame, chrome);
        }

        painted
    }

    /// The temporary `MASTER` site marker — `GameManager_SelectSite`
    /// (`game_manager.cpp:1366-1398`).
    ///
    /// The oracle spawns a `MASTER` unit for the selecting team, makes it the
    /// `GameManager_SelectedUnit` and moves it onto the chosen cell, so the map
    /// draws the selected-unit indicator around it. `MASTER` has no body resource
    /// in the game data (`UNIT_TYPES_WITHOUT_SPRITE_DATA`), and the port draws
    /// such a unit as its team marker; the marker plus the blinking selection
    /// frame is therefore the visible pointer over the cell the player chooses.
    /// The scan/range rings are drawn separately by
    /// [`Self::draw_proximity_zones`], as in the oracle.
    fn draw_site_marker(&self, frame: &mut RgbaBuffer, chrome: &crate::chrome::Chrome) -> u32 {
        let palette = crate::panels::UiPalette::from_big_image(&chrome.frame);
        let half = LANDING_CELL / 2;
        let cx = LANDING_AREA.ulx + i32::from(self.cursor.x) * LANDING_CELL + half;
        let cy = LANDING_AREA.uly + i32::from(self.cursor.y) * LANDING_CELL + half;
        let zoom = LANDING_CELL as u32;

        let mut painted = crate::render::draw_marker(frame, (cx, cy), self.team.0, zoom);
        painted += crate::render::draw_unit_selector(
            frame,
            &palette.palette_rgba(),
            (cx, cy),
            false,
            zoom,
            0xFF,
        );

        painted
    }

    /// Simplified map with surface colors — only without `.WRL` data.
    fn draw_flat_map(&self, frame: &mut RgbaBuffer) -> u32 {
        let style = TileStyle::default();
        let mut painted = 0;

        for grid_y in 0..MAP_HEIGHT {
            for grid_x in 0..MAP_WIDTH {
                let surface = self.surface.get(grid_x, grid_y);
                let color = if surface == Surface::NONE {
                    style.unknown
                } else {
                    style.base_color(surface)
                };

                painted += frame.fill_rect(
                    PixelRect::new(
                        LANDING_AREA.ulx + i32::from(grid_x) * LANDING_CELL,
                        LANDING_AREA.uly + i32::from(grid_y) * LANDING_CELL,
                        LANDING_CELL,
                        LANDING_CELL,
                    ),
                    color,
                );
            }
        }

        painted
    }

    /// `MessageManager_DrawMessage` message window: map darkening by
    /// palette and one line `Select starting location.`
    fn draw_message(&self, frame: &mut RgbaBuffer, palette: &crate::panels::UiPalette) -> u32 {
        self.draw_message_block(frame, palette, &[MESSAGE_TEXT])
    }

    /// The oracle's wait box over the confirmed selection (`_(6da5)`,
    /// `Remote_SiteSelectMenu`, `remote.cpp:1677`).
    ///
    /// The network start phase leaves the first player on this screen until every
    /// peer's packet 12 is in; without the message the confirmed screen is
    /// indistinguishable from a live choice (and a player reads the window as hung).
    pub fn draw_wait_message(&self, frame: &mut RgbaBuffer, menu: &MenuAssets) -> u32 {
        let palette = self.palette(menu);

        self.draw_message_block(frame, &palette, &WAITING_TEXT)
    }

    /// Palette of the landing screen: the `.WRL` system colors over the menu palette.
    fn palette(&self, menu: &MenuAssets) -> crate::panels::UiPalette {
        match &self.terrain {
            Some(terrain) if !terrain.is_empty() => {
                menu.palette.with_wrl_palette(terrain.palette())
            }
            _ => menu.palette,
        }
    }

    /// `MessageManager_DrawMessageBox`: darken the window area by the palette and
    /// draw the text lines (`_MessageManager_WrapText`: one `Text_GetHeight` per row
    /// over the base height of 20, `message_manager.cpp:72,178`).
    fn draw_message_block(
        &self,
        frame: &mut RgbaBuffer,
        palette: &crate::panels::UiPalette,
        lines: &[&str],
    ) -> u32 {
        let font = GnwFontId::Font5.font();
        let width = lines
            .iter()
            .map(|line| font.text_width(line))
            .max()
            .unwrap_or(0)
            + MESSAGE_TEXT_LEFT * 2;
        let height = MESSAGE_BASE_HEIGHT + MESSAGE_LINE_HEIGHT * lines.len() as i32;
        let rect = PixelRect::new(
            LANDING_AREA.ulx,
            LANDING_AREA.uly + MESSAGE_TOP_OFFSET,
            width,
            height,
        );
        let mut painted = 0;

        // `ResourceManager_DarkeningColorIndexTable`: `max(7, c/4)*31/63`
        // and the nearest palette color (`Color_MapColor`) — as in C++, where the map
        // is stored as indices rather than RGB. Cache by source color: in the window area
        // there are only a few dozen palette colors, while `map_color` is a 256-entry scan.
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
                        let dark = color.darken(1);
                        let mapped = palette.map_color([dark.r, dark.g, dark.b]);
                        cache.insert(key, mapped);
                        mapped
                    }
                };

                if frame.set(x, y, mapped) {
                    painted += 1;
                }
            }
        }

        let mut drawn = 0;

        for (index, line) in lines.iter().enumerate() {
            drawn += draw_text_gnw_shadowed(
                frame,
                rect.ulx + MESSAGE_TEXT_LEFT,
                rect.uly + MESSAGE_TEXT_TOP + MESSAGE_LINE_HEIGHT * index as i32,
                font,
                line,
                palette.rgba(MESSAGE_TEXT_COLOR),
                Rgba::BLACK,
                Rgba::BLACK,
            )
            .max(0) as u32;
        }

        painted + drawn
    }

    /// `GameManager_GetWindowCursor` cursor in the frame (`Cursor_RenderToBuffer`).
    fn draw_cursor(
        &self,
        frame: &mut RgbaBuffer,
        cursors: &CursorSet,
        palette: &crate::panels::UiPalette,
        x: i32,
        y: i32,
    ) -> u32 {
        let (id, frame_index) = match Self::screen_to_grid(x, y) {
            Some(grid) if self.is_valid_at(grid) => (crate::cursor::CursorId::UnitGo, 0),
            Some(_) => (crate::cursor::CursorId::UnitNoGo, 0),
            None => (crate::cursor::CursorId::Hand, 0),
        };
        let Some(image) =
            crate::cursor::cursor_image(cursors, &palette.palette_rgba(), id, frame_index)
        else {
            return 0;
        };
        let left = x - image.hot_x;
        let top = y - image.hot_y;
        let mut painted = 0;

        for py in 0..image.height {
            for px in 0..image.width {
                let Some([r, g, b, a]) = image.pixel(px, py) else {
                    continue;
                };

                if a == 0 {
                    continue;
                }

                if frame.set(
                    left + px as i32,
                    top + py as i32,
                    Rgba::from_rgba([r, g, b, a]),
                ) {
                    painted += 1;
                }
            }
        }

        painted
    }
}

/// `.WRL` tiles on the landing map — `Gfx_DecodeMapTile` sampling
/// (zoom 4: 64×64 → 4×4).
pub fn draw_terrain(frame: &mut RgbaBuffer, terrain: &TerrainAtlas) -> u32 {
    let (width, height) = terrain.size();
    let mut painted = 0;

    for grid_y in 0..height {
        for grid_x in 0..width {
            let rect = PixelRect::new(
                LANDING_AREA.ulx + i32::from(grid_x) * LANDING_CELL,
                LANDING_AREA.uly + i32::from(grid_y) * LANDING_CELL,
                LANDING_CELL,
                LANDING_CELL,
            );

            painted += terrain.render_tile_cpp_into(frame, (grid_x, grid_y), rect);
        }
    }

    painted
}

/// Window cursor for a frame point on the landing screen —
/// `GameManager_GetWindowCursor` (`game_manager.cpp:4263`).
///
/// * outside the map area — `HANDPTR`;
/// * a valid cell — `CURSOR_UNIT_GO`;
/// * an invalid one — `CURSOR_UNIT_NO_GO`.
pub fn cursor_for_screen_point(
    landing: &LandingScreen,
    x: i32,
    y: i32,
) -> Option<crate::cursor::CursorId> {
    let grid = LandingScreen::screen_to_grid(x, y)?;

    Some(if landing.is_valid_at(grid) {
        crate::cursor::CursorId::UnitGo
    } else {
        crate::cursor::CursorId::UnitNoGo
    })
}

#[cfg(test)]
#[path = "landing_tests.rs"]
mod tests;
