//! Presentation state types and timing constants of the visual layer.
//!
//! Split from `lib` under HR-2.2; behaviour-neutral.

use super::*;

/// Cursor anchor of the running zoom-in series — [`App::zoom_to`].
///
/// The target of a zoom-in series is **one** cell: the cell under the pointer when
/// the series started. Re-reading "the cell under the pointer" every step would
/// make the target slide away (the camera pan changes the world point under the
/// fixed pointer pixel, and the pointer cell drifts across the cells), so the cell
/// is latched here. A step continues the series only from exactly the camera and
/// pointer state the previous step left; any other step — a pointer move, a camera
/// move between the steps, a zoom-out — starts a new series at the cell under the
/// pointer of that step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ZoomAnchor {
    /// Zoom level the previous step of the series reached.
    pub(crate) zoom: u32,
    /// Camera centre the previous step of the series left.
    pub(crate) center: (i32, i32),
    /// Pointer point in map-view pixels of the series.
    pub(crate) screen: (i32, i32),
    /// Cell under the pointer when the series started.
    pub(crate) cell: (i16, i16),
}

/// Visual frame clock of one unit.
///
/// Each counter lives independently: the builder advances frames at 10 Hz
/// ([`BUILDER_ANIM_FRAME_SECONDS`]), an `ANIMATED` building — on every C++ tick
/// ([`SENTRY_ANIM_FRAME_SECONDS`]), a `SPINNING_TURRET` radar — on every C++
/// `UnitsManager_ProcessOrder` tick ([`SPINNING_TURRET_ANIM_FRAME_SECONDS`]),
/// and a walking `COMMANDO`/`INFANTRY` — once per order tick
/// ([`ORDER_TICK_SECONDS`]), the port of the `Move()` walk block.
/// There are no factory frames: C++ does not
/// advance them by time, the palette provides the blinking. All of them — for the frame only and
/// not part of the snapshot/CRC.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct FrameAnim {
    /// Seconds since the last builder frame shift.
    pub(crate) builder_elapsed: f32,
    /// `0` — `+16` (construction start), `1` — `+24`, `2` — `+32` (C++ `+8`).
    pub(crate) builder_step: u8,
    /// Seconds since the last `ProcessOrderSentry` tick.
    pub(crate) sentry_elapsed: f32,
    /// `ProcessOrderSentry` tick number (ANIMATED building).
    pub(crate) sentry_step: u32,
    /// Seconds since the last `SpinningTurretAdvanceAnimation` tick.
    pub(crate) turret_elapsed: f32,
    /// `SpinningTurretAdvanceAnimation` tick number (`SPINNING_TURRET`).
    pub(crate) turret_step: u32,
    /// Seconds since the last `Move()` walk-block advance.
    pub(crate) walk_elapsed: f32,
    /// `Move()` walk block, `0..`[`crate::render::INFANTRY_WALK_BLOCKS`].
    pub(crate) walk_step: u32,
}

/// Visual "growth" transition from `scaler_adjust` to full size.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GrowthAnim {
    /// Scale at the first frame (`render::scaler_scale`), 1/16..1/2.
    pub(crate) start: f32,
    /// Animation seconds; after [`GROWTH_ANIM_SECONDS`] — full size.
    pub(crate) elapsed: f32,
}

/// Flight-bob clock of one hovering air unit — `UnitInfo::ShakeAir`.
///
/// C++ (`unitinfo.cpp:4636-4678`): every `Animate()` call (one order tick,
/// [`ORDER_TICK_SECONDS`]) advances the 6-bit `moved` counter and on every even
/// tick shifts the sprite by one pixel along `DIRECTION_OFFSETS[moved / 8]`,
/// alternating sign every four ticks; the shadow moves three times as far.
/// The offsets add up to a 2-pixel swing and cancel at the end of each 8-tick
/// block. Frame only — not part of the snapshot/CRC.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct HoverAnim {
    /// Seconds since the last `ShakeAir` step.
    pub(crate) elapsed: f32,
    /// C++ `moved` counter, `0..64`.
    pub(crate) step: u8,
}

/// Water-bob clock of one sea unit — `UnitInfo::ShakeWater`.
///
/// C++ (`unitinfo.cpp:4592-4634`): every `Animate()` call (one order tick,
/// [`ORDER_TICK_SECONDS`]) advances the unbounded `moved` counter; on every 32nd
/// tick the sprite is pushed one pixel along `DIRECTION_OFFSETS[moved / 64]` and
/// on the next 32nd tick pulled back, so a ship rocks around its anchor.
/// Frame only — not part of the snapshot/CRC.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct WaterBobAnim {
    /// Seconds since the last `ShakeWater` step.
    pub(crate) elapsed: f32,
    /// C++ `moved` counter of the water bob.
    pub(crate) step: u32,
}

/// Seconds per frame of the builder working cycle.
///
/// C++ `UnitsManager_ProcessOrderBuild` advances the frame every second tick
/// (`moved & 1`), and the original tick is ~30 Hz; here the frames go by real
/// interface time, 10 frames/s — the `+16 → +24 → +32` cycle in 0.3 s.
pub const BUILDER_ANIM_FRAME_SECONDS: f32 = 0.1;

/// Number of frames in the construction marker cycle — `BLDMRK1..5`
/// (`DrawMap_BuildMarkImages`, `drawmap.cpp:49`).
pub const BUILD_MARKER_FRAMES: usize = 5;

/// Seconds per construction marker blinking frame.
///
/// C++ changes the frame every three map redraws (`DrawMap_BuildMMarkDelayCounter`
/// = 3), and the map is drawn ~30 times per second → ~10 frames/s. The port takes the same
/// frequency through the visual clock, because its frame rate is not 30 Hz.
pub const BUILD_MARKER_FRAME_SECONDS: f32 = 0.1;

/// Seconds per `ProcessOrderSentry` frame (`ANIMATED` building, RADAR).
///
/// C++ advances the frame on every order processing tick (`UnitsManager_ProcessTick`
/// → `UnitsManager_ProcessOrders` → `UnitsManager_ProcessOrderSentry`), and the tick —
/// ~30 Hz (`TickTimer`, `timer_get`). In the interactive mode this clock follows real
/// `dt`: 1/30 s per frame, 16 RADAR frames — a revolution in ~0.53 s.
pub const SENTRY_ANIM_FRAME_SECONDS: f32 = 1.0 / 30.0;

/// Seconds per `SpinningTurretAdvanceAnimation` frame (`SPINNING_TURRET`: AWAC,
/// SCANNER).
///
/// C++ calls `UnitInfo::SpinningTurretAdvanceAnimation`
/// (`units_manager.cpp:3263-3266` → `unitinfo.cpp:3891`) from
/// `UnitsManager_ProcessOrder`, i.e. on every order-processing tick — exactly the
/// tick of [`ORDER_TICK_SECONDS`] (`TIMER_FPS_TO_MS(24)` ≈ 42 ms). One turn:
/// `AWAC`'s 30-frame radar in ~1.25 s, `SCANNER`'s 16-frame one in ~0.67 s.
/// Frame-only: the simulation keeps the C++ `turret_image_index`, the port does
/// not advance it, so the snapshot/CRC do not change; `dt = 0` (QA/headless)
/// gives the static C++ frame.
pub const SPINNING_TURRET_ANIM_FRAME_SECONDS: f32 = ORDER_TICK_SECONDS;

/// Period of one C++ order-processing tick, seconds.
///
/// `GameManager_IsTickDue` (`game_manager.cpp:5103`) lets a tick through when
/// `TickTimer_HaveTimeToThink(TIMER_FPS_TO_MS(24))` is `false`; the tick then
/// re-stamps `TickTimer_LastTimeStamp` (`:5178`), so a tick is due every
/// `TIMER_FPS_TO_MS(24) = 1000/24 ≈ 42 ms` (`timer.h:27`). All per-tick order
/// animations (`UnitsManager_ProcessOrderAwaitScaling`, the builder frame, the
/// `ProcessOrderSentry` step) run at this rate. Frame-only: the constant is not
/// part of the snapshot/CRC.
pub const ORDER_TICK_SECONDS: f32 = 0.042;

/// Number of `scaler_adjust` steps of the building "growth".
///
/// `UnitInfo::PrepareConstructionSite` (`unitinfo.cpp:4141`) sets
/// `scaler_adjust = 4`; `UnitsManager_ProcessOrderAwaitScaling`
/// (`units_manager.cpp:3159-3173`) decrements it once per order tick — 4 → 3 → 2 → 1 → 0,
/// i.e. `2^-n` = 1/16 → 1/8 → 1/4 → 1/2 → 1 (`UnitInfo::RenderSprite`,
/// `unitinfo.cpp:3085`; [`crate::render::scaler_scale`]). Four ticks in total.
pub const GROWTH_ANIM_STEPS: u32 = 4;

/// Duration of the visual unit "growth", seconds.
///
/// C++ takes [`GROWTH_ANIM_STEPS`] order ticks ([`ORDER_TICK_SECONDS`]) to go from
/// `scaler_adjust = 4` to `0`, so a building is at full size at
/// `4 × 42 ms = 168 ms` after the scale order. In the interactive mode the port
/// smooths the same four steps linearly over this time; `dt = 0` (QA/headless)
/// immediately gives full size, so that the frames remain deterministic.
/// (The previous value of 1 s was ~6× slower than the oracle.)
pub const GROWTH_ANIM_SECONDS: f32 = GROWTH_ANIM_STEPS as f32 * ORDER_TICK_SECONDS;

/// Speed of the visible unit movement on the map — cells per second.
///
/// Original: `UnitInfo::Move` (`unitinfo.cpp:1730`) moves the unit by `velocity`
/// pixels per tick, and `Paths_CalculateStep` (`paths.cpp:292`) limits
/// `max_velocity` to eight pixels; the tick is about 30 Hz (`TickTimer`,
/// `timer_get`). One cell — `GFX_MAP_TILE_SIZE = 64` px: 8 × 30 / 64 ≈
/// **3.75 cells/s**. We take 4 — this way the frame passes the route in the same time
/// as the pixel movement in C++.
///
/// The simulation itself paces every routed unit to this rate
/// (`max_core::MOVEMENT_CELLS_PER_SECOND`, the per-tick movement budget), so the
/// sprite is drawn on the simulation position and this value only remains the budget
/// of the fallback frame route (a position write the simulation did not walk).
pub const VISUAL_CELLS_PER_SECOND: f32 = 4.0;

/// A jump larger than this number of cells is not a route but a teleport/state
/// synchronization: the visual position is set to the target without animation.
///
/// The movement budget does **not** reach this branch: a routed unit is drawn on the
/// simulation pixel (`max_core::MOVEMENT_CELLS_PER_SECOND`, 4-5 pixels per tick).
/// A save/load or a transport synchronization keeps the snap: the route is
/// unknown there.
pub const VISUAL_TELEPORT_CELLS: i32 = 6;

/// One step of a unit visual route: the point in cells and the movement direction
/// to it (`Paths_GetAngle`, 0..7).
///
/// The angle is stored **per segment**, not read from `UnitInfo::angle` at
/// the frame moment. This queue is the fallback of a position write the simulation
/// did not walk (save/load, transport/state synchronization): the simulation has
/// already turned toward the next cell — or gone further — while the sprite still
/// walks this segment. Without the angle snapshot the frame would show a turn
/// 45–90° before the sprite reached the turn cell: the unit would "look" sideways
/// while moving straight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct VisualStep {
    /// Cell coordinate (fractional — at intermediate jump points).
    pub(crate) x: f32,
    /// Cell coordinate (fractional).
    pub(crate) y: f32,
    /// Movement direction toward this point: `Paths_GetAngle(dx, dy)`.
    pub(crate) angle: u8,
    /// Movement points the simulation spent to enter this cell
    /// (`Paths_CalculateStep`: `normalized_cost`). It is subtracted from the
    /// displayed speed when the sprite finishes the step, so the corner panel's
    /// `Speed` row falls exactly as the unit visually walks the fallback route.
    pub(crate) speed: u16,
}

/// A dead unit whose sprite still has a route to the point where the simulation
/// killed it — a **presentation corpse**.
///
/// A routed unit is drawn on the simulation position (the simulation paces the
/// route itself), so it needs no record. This is the fallback of a save/load or a
/// transport/state synchronization: the frame walks the un-simulated route at
/// [`VISUAL_CELLS_PER_SECOND`] while the unit may be killed and removed by
/// `unit_order::progress_explosion` → `access::build_clearing` in the middle of its
/// blast. The record keeps the last simulation snapshot and the death point, so the
/// corpse finishes the walk to the death cell instead of freezing (or vanishing) in
/// mid-air.
///
/// Frame only: not part of the snapshot/CRC and never read by the simulation.
#[derive(Debug, Clone, PartialEq)]
pub struct CorpseVisual {
    /// Last simulation snapshot of the unit (drawn while the walk lasts).
    pub unit: UnitInfo,
    /// The frame-space point the simulation died on — the same space as
    /// `visual_target` (cell center for ground/sea, `x/y / 64` for an aircraft).
    pub death: (f32, f32),
}

/// Selected unit order at the tick start — for auto-selection
/// (`Preferences::auto_select`) after the order completes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrderSnapshot {
    /// Unit id at the snapshot moment.
    pub id: UnitId,
    /// Order (`UnitInfo::orders`).
    pub orders: UnitOrder,
    /// Execution state (`UnitInfo::state`).
    pub state: UnitOrderState,
    /// Whether there was a route (`UnitInfo::path`).
    pub has_path: bool,
    /// Movement points at the tick start (`UnitInfo::speed`).
    pub speed: u16,
}
