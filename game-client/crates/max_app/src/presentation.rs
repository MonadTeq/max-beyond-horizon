//! Presentation clock and focus policy of the SDL client (task 1.4.2).
//!
//! Rendering is presentation: it observes the simulation and never drives it
//! (guardrail A2, `cicd/scripts/check_render_readonly.py`). This module
//! keeps that split true for **time** as well:
//!
//! * the simulation advances in fixed [`SIMULATION_DT`] steps at
//!   [`SIMULATION_HZ`], whatever the display refresh rate is — a 144 Hz frame
//!   plans zero or one 60 Hz step, and the same scenario produces byte-identical
//!   `snapshot_bytes`/`state_digest` at 60 Hz, 144 Hz or after a DPI change;
//! * [`FramePacer`] only decides when to draw the next frame; a late frame never
//!   injects extra simulation steps (the accumulated backlog is capped, and
//!   [`FixedStepClock::reset`] drops it after alt-tab);
//! * [`FrameLimiter`] is the independent hard ceiling of the drawn frame rate
//!   ([`MAX_RENDER_FPS`] = 200): no loop path may present more frames per second,
//!   again without touching the simulation clock;
//! * [`PresentationState`] records focus/minimize/occlusion. Alt-tab changes
//!   **drawing only**: it neither resets the state nor touches the explicit
//!   pause flag (`Alt+P`), and it is not visible to the network loop, so
//!   barrier timeouts keep their own clock.
//!
//! Everything here is pure except [`FramePacer::wait`], which sleeps; the
//! schedule itself is computed by [`FramePacer::plan_wait`] and is tested with
//! synthetic instants.

use std::time::{Duration, Instant};

/// Fixed simulation rate (the original game ticks at the 60 Hz frame rate).
pub const SIMULATION_HZ: u32 = 60;

/// Hard ceiling of the drawn frame rate (owner requirement 2026-11-30).
///
/// The main loop may never present more than 200 frames per second: above that
/// the picture gains nothing a display can show, while the GPU/CPU load (and
/// coil whine) keeps growing. The ceiling is enforced by [`FrameLimiter`] as an
/// independent **render wait**, next to the 60 Hz [`FramePacer`]: it never
/// touches the simulation clock ([`FixedStepClock`]), so the snapshot/CRC of a
/// scenario do not depend on it.
pub const MAX_RENDER_FPS: u32 = 200;

/// One simulation step, seconds ([`SIMULATION_HZ`]).
pub const SIMULATION_DT: f32 = 1.0 / SIMULATION_HZ as f32;

/// The same step in `f64` — the clock accumulator uses it so that 6000 frames
/// of `1/60 s` average exactly 6000 steps (the `f32` constant is a rounded
/// value and would lose one step over a few minutes).
pub const SIMULATION_STEP_SECS: f64 = 1.0 / SIMULATION_HZ as f64;

/// Largest wall-clock delta a single frame may contribute, seconds.
///
/// Longer stalls (debugger, alt-tab, a slow first frame) are truncated: the
/// simulation does not try to replay an unbounded amount of time in one burst.
pub const MAX_FRAME_DT: f32 = 0.25;

/// Default cap of simulation steps executed for one rendered frame.
pub const MAX_STEPS_PER_FRAME: u32 = 4;

/// Converts wall-clock frame deltas into a whole number of fixed simulation steps.
#[derive(Debug, Clone)]
pub struct FixedStepClock {
    accumulator: f64,
    max_steps: u32,
    dropped: u64,
}

impl Default for FixedStepClock {
    fn default() -> Self {
        Self::new()
    }
}

impl FixedStepClock {
    /// Clock with the default step cap ([`MAX_STEPS_PER_FRAME`]).
    pub fn new() -> Self {
        Self::with_max_steps(MAX_STEPS_PER_FRAME)
    }

    /// Clock with an explicit cap of steps per frame (at least one).
    pub fn with_max_steps(max_steps: u32) -> Self {
        Self {
            accumulator: 0.0,
            max_steps: max_steps.max(1),
            dropped: 0,
        }
    }

    /// Registers `dt` seconds of wall-clock time and returns how many
    /// [`SIMULATION_DT`] steps a frame must run now (never more than the cap).
    ///
    /// The remainder stays in the accumulator, so 144 Hz frames alternate
    /// between zero and one step and average exactly 60 steps per second.
    pub fn plan(&mut self, dt: f64) -> u32 {
        let dt = if dt.is_finite() {
            dt.clamp(0.0, f64::from(MAX_FRAME_DT))
        } else {
            0.0
        };

        self.accumulator += dt;

        let step = SIMULATION_STEP_SECS;
        // The epsilon keeps exact multiples (60 frames of 1/60 s) from losing a
        // step to floating-point rounding.
        let due = (self.accumulator / step + 1e-9).floor().max(0.0);
        let steps = (due as u64).min(u64::from(self.max_steps)) as u32;

        self.accumulator -= f64::from(steps) * step;

        if due > f64::from(steps) {
            self.dropped += due as u64 - u64::from(steps);
        }

        // Drain an alt-tab-sized backlog over the next few frames instead of one
        // spike: the accumulator never holds more than the cap.
        let ceiling = step * f64::from(self.max_steps);
        if self.accumulator > ceiling {
            self.accumulator = ceiling;
        }

        steps
    }

    /// Drops the accumulated time (focus regained, window restored): the next
    /// frame starts a new cadence instead of replaying the time spent away.
    pub fn reset(&mut self) {
        self.accumulator = 0.0;
    }

    /// Fraction of a step already accumulated, `0.0..1.0`.
    pub fn accumulated(&self) -> f32 {
        (self.accumulator / SIMULATION_STEP_SECS) as f32
    }

    /// Steps dropped because of the per-frame cap (diagnostics only).
    pub fn dropped_steps(&self) -> u64 {
        self.dropped
    }
}

/// Sleeps until the next frame deadline; never touches the simulation.
#[derive(Debug, Clone)]
pub struct FramePacer {
    period: Duration,
    deadline: Instant,
}

/// Second, independent render wait: a hard ceiling of [`MAX_RENDER_FPS`].
///
/// [`FramePacer`] sets the *cadence* of the drawn frame (the simulation rate),
/// while this limiter is the **upper bound**: whatever the loop does — a cheap
/// frame, a focus resync, a future pacing change — two drawn frames can never be
/// closer than [`Self::period`]. It is a render wait only: the simulation steps
/// come from [`FixedStepClock`], which converts wall-clock time into whole
/// `1/60 s` steps, so the ceiling cannot change the snapshot/CRC.
///
/// The deadline logic is a plain `f64`/`Instant` computation ([`Self::plan_wait`])
/// and is unit-tested with synthetic instants; [`Self::wait`] is the only
/// sleeping part.
#[derive(Debug, Clone)]
pub struct FrameLimiter {
    period: Duration,
    deadline: Instant,
    /// Frames the limiter actually delayed (diagnostics).
    delayed: u64,
}

impl Default for FrameLimiter {
    fn default() -> Self {
        Self::at_max_fps()
    }
}

impl FrameLimiter {
    /// Limiter at the hard ceiling ([`MAX_RENDER_FPS`]).
    pub fn at_max_fps() -> Self {
        Self::at_hz(MAX_RENDER_FPS)
    }

    /// Limiter at `hz` frames per second (clamped to `1..=1000`).
    pub fn at_hz(hz: u32) -> Self {
        let hz = hz.clamp(1, 1000);
        let period = Duration::from_secs_f64(1.0 / f64::from(hz));

        Self {
            period,
            deadline: Instant::now(),
            delayed: 0,
        }
    }

    /// Shortest allowed interval between two drawn frames.
    pub fn period(&self) -> Duration {
        self.period
    }

    /// Time to sleep before the next frame may be drawn, from `now`.
    ///
    /// `0` once the deadline has passed: a slow frame is not compensated by a
    /// burst of faster ones (the ceiling is an upper bound, not a target rate).
    pub fn plan_wait(&self, now: Instant) -> Duration {
        self.deadline.saturating_duration_since(now)
    }

    /// Restarts the cadence from `now` (the next frame is due immediately).
    ///
    /// Used on an alt-tab return, next to [`FramePacer::resync`]: the time spent
    /// away must not turn into a burst of frames.
    pub fn resync(&mut self, now: Instant) {
        self.deadline = now;
    }

    /// Frames the limiter actually delayed.
    pub fn delayed_frames(&self) -> u64 {
        self.delayed
    }

    /// Advances the deadline after a frame that started at `now`.
    ///
    /// The next frame is never due earlier than one period after a frame that
    /// has **started**: that is what makes the ceiling hard (a frame already in
    /// progress cannot be shortened, and the first frame after a resync must not
    /// squeeze a second one into less than a period).
    fn advance(&mut self, now: Instant) {
        self.deadline = now + self.period;
    }

    /// Plans the wait of a frame that starts at `now` and advances the cadence.
    ///
    /// The pure half of [`Self::wait`]: a test can drive the limiter with a
    /// synthetic clock and prove the produced frame rate never exceeds the
    /// ceiling.
    pub fn schedule(&mut self, now: Instant) -> Duration {
        let wait = self.plan_wait(now);

        if !wait.is_zero() {
            self.delayed += 1;
        }

        self.advance(now + wait);

        wait
    }

    /// Sleeps until the next drawn frame may start and advances the cadence.
    pub fn wait(&mut self) {
        let wait = self.schedule(Instant::now());

        if !wait.is_zero() {
            std::thread::sleep(wait);
        }
    }
}

impl Default for FramePacer {
    fn default() -> Self {
        Self::at_hz(SIMULATION_HZ)
    }
}

impl FramePacer {
    /// Pacer at `hz` frames per second (clamped to `1..=1000`).
    pub fn at_hz(hz: u32) -> Self {
        let hz = hz.clamp(1, 1000);
        let period = Duration::from_secs_f64(1.0 / f64::from(hz));

        Self {
            period,
            deadline: Instant::now(),
        }
    }

    /// Pacer at [`SIMULATION_HZ`].
    pub fn at_60hz() -> Self {
        Self::at_hz(SIMULATION_HZ)
    }

    /// Frame period.
    pub fn period(&self) -> Duration {
        self.period
    }

    /// Time to sleep before the next frame, from `now` (`0` once the deadline
    /// has passed — a late frame is not compensated, there is no catch-up burst).
    pub fn plan_wait(&self, now: Instant) -> Duration {
        self.deadline.saturating_duration_since(now)
    }

    /// Restarts the cadence from `now` (the next frame is due immediately).
    ///
    /// Called after alt-tab / restore: the time spent away does not turn into a
    /// burst of frames or simulation steps.
    pub fn resync(&mut self, now: Instant) {
        self.deadline = now;
    }

    /// Advances the deadline after a frame that woke up at `now`.
    ///
    /// On time (`next > now`) the cadence is kept exactly; an overrun starts the
    /// next frame at once (`deadline = now`). The debt is dropped either way — no
    /// catch-up burst — but a late frame must not be padded with a whole extra
    /// period, or a path whose work exceeds the period would run at
    /// `work + period` per frame instead of `work`.
    fn advance(&mut self, now: Instant) {
        let next = self.deadline + self.period;

        self.deadline = if next > now { next } else { now };
    }

    /// Sleeps until the next frame deadline and schedules the one after it.
    pub fn wait(&mut self) {
        let wait = self.plan_wait(Instant::now());

        if !wait.is_zero() {
            std::thread::sleep(wait);
        }

        self.advance(Instant::now());
    }
}

/// Wall-clock frame timings of the presentation loop (60 Hz budget evidence).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrameStats {
    /// Rendered frames measured.
    pub frames: u64,
    /// Total frame time, nanoseconds.
    pub total_ns: u64,
    /// Longest frame, nanoseconds.
    pub max_ns: u64,
    /// Frames longer than the 60 Hz budget (16.67 ms).
    pub over_budget: u64,
    /// Last wall-clock frame period between two drawn frames, nanoseconds.
    pub interval_ns: u64,
    /// Longest (fastest) instantaneous rate seen, in hundredths of a frame per
    /// second (`1_000_000` = 10000 fps; diagnostics only).
    pub max_fps_centi: u32,
    /// Frames whose instantaneous rate exceeded [`MAX_RENDER_FPS`]: the hard
    /// ceiling evidence of the main loop (must stay `0`).
    pub over_max_fps: u64,
}

impl FrameStats {
    /// Registers one frame's work time.
    pub fn record(&mut self, duration: Duration) {
        let ns = duration.as_nanos() as u64;

        self.frames += 1;
        self.total_ns = self.total_ns.saturating_add(ns);
        self.max_ns = self.max_ns.max(ns);
        if ns > crate::profile::FRAME_BUDGET_NS {
            self.over_budget += 1;
        }
    }

    /// Registers the wall-clock period between two drawn frames.
    ///
    /// This is the measured frame rate (the work time of [`Self::record`] does
    /// not include the pacer/limiter waits). A zero period is ignored: the very
    /// first frame has no predecessor.
    pub fn record_interval(&mut self, period: Duration) {
        if period.is_zero() {
            return;
        }

        let ns = period.as_nanos() as u64;

        self.interval_ns = ns;
        let fps = 1e9 / ns as f64;
        let centi = (fps * 100.0).round() as u32;
        self.max_fps_centi = self.max_fps_centi.max(centi);
        if fps > f64::from(MAX_RENDER_FPS) {
            self.over_max_fps += 1;
        }
    }

    /// Average frame time in milliseconds (`0.0` when no frames were measured).
    pub fn avg_ms(&self) -> f64 {
        self.total_ns
            .checked_div(self.frames)
            .map(|ns| ns as f64 / 1_000_000.0)
            .unwrap_or(0.0)
    }

    /// Measured frame rate of the last interval, frames per second.
    pub fn fps(&self) -> f64 {
        if self.interval_ns == 0 {
            0.0
        } else {
            1e9 / self.interval_ns as f64
        }
    }

    /// Longest (fastest) measured rate, frames per second.
    pub fn max_fps(&self) -> f64 {
        f64::from(self.max_fps_centi) / 100.0
    }

    /// Longest frame in milliseconds.
    pub fn max_ms(&self) -> f64 {
        self.max_ns as f64 / 1_000_000.0
    }

    /// One line for the log (`MAX_TICK_PROFILE=1`).
    pub fn summary(&self) -> String {
        format!(
            "PRESENT: frames={} avg={:.2}ms max={:.2}ms over_16.67ms={} fps={:.1} max_fps={:.1} \
             over_{}fps={}",
            self.frames,
            self.avg_ms(),
            self.max_ms(),
            self.over_budget,
            self.fps(),
            self.max_fps(),
            MAX_RENDER_FPS,
            self.over_max_fps
        )
    }
}

/// Presentation-only state of the window: focus, minimize, occlusion.
///
/// Re-exported from `max_render::presentation`, where the SDL window lives:
/// the focus flags belong to presentation, next to the geometry.
pub use max_render::presentation::PresentationState;

#[cfg(test)]
#[path = "presentation_tests.rs"]
mod tests;
