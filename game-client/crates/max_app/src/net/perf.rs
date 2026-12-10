//! Per-frame profile of a windowed lockstep session (`MAX_NET_PROFILE=1`).
//!
//! The network session draws one frame and runs one simulation tick per
//! [`super::frame::FRAME_INTERVAL`] (60 Hz). The frame work is split into the
//! four phases that own it:
//!
//! * **pump** — draining the transport and waiting for the frame deadline
//!   (`wait_next_frame`, mostly an idle wait);
//! * **tick** — one simulation step (`App::session_tick` inside
//!   `session_step`);
//! * **render** — polling the input, drawing the frame and presenting it
//!   (`FrameSink::render`; the poll/order part is folded into this phase);
//! * **present** — the final upload/blit nested inside `render`, so
//!   `render − present` is the drawing cost;
//! * **send** — the outgoing command broadcast and the packet-01 frame barrier.
//!
//! The probe is observation only: it reads `Instant` around the existing calls,
//! never touches the simulation and never branches on its values. It is off
//! unless `MAX_NET_PROFILE` is truthy (`1`/`true`/`yes`/`on`), so a normal run
//! pays one `OnceLock` read at the four hook points. The line is written to the
//! game log:
//!
//! `NETPROF: frames=... elapsed=...s fps=... pump_avg=... tick_avg=...
//!  render_avg=... send_avg=... frame_avg=...`
//!
//! `frame_avg` is the measured wall period between counted frames (the pacer
//! sleeps to the 60 Hz deadline when the work is shorter than the period);
//! `pump_avg` includes that sleep. The work of the frame is
//! `tick + render + send + input/orders`, and `fps` is the real drawing rate.
//!
//! The packet-01 frame barrier is sent exactly once per drawn frame
//! (`turn_loop::send_frame_barrier`), so `fps` is also the 01 packet rate of
//! the session; the barrier packets (00/45/52/53/54) are counted separately by
//! `PacketHistogram` in the `network:` report line.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Instant;

use crate::profile::{format_ns, MeterStats};

/// Index of a measured phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Pump = 0,
    Tick = 1,
    Render = 2,
    Send = 3,
    /// The final blit/upload of the drawn frame, nested inside `Render`.
    Present = 4,
}

const PHASES: usize = 5;

static COUNTS: [AtomicU64; PHASES] = [const { AtomicU64::new(0) }; PHASES];
static TOTALS: [AtomicU64; PHASES] = [const { AtomicU64::new(0) }; PHASES];
static MAXES: [AtomicU64; PHASES] = [const { AtomicU64::new(0) }; PHASES];

static FRAMES: AtomicU64 = AtomicU64::new(0);
static FIRST_FRAME_NS: AtomicU64 = AtomicU64::new(0);
static LAST_FRAME_NS: AtomicU64 = AtomicU64::new(0);

fn env_enabled() -> bool {
    static ENV: OnceLock<bool> = OnceLock::new();

    *ENV.get_or_init(|| {
        std::env::var("MAX_NET_PROFILE")
            .map(|value| {
                matches!(
                    value.trim().to_ascii_lowercase().as_str(),
                    "1" | "true" | "yes" | "on"
                )
            })
            .unwrap_or(false)
    })
}

/// Whether the network frame probe is enabled.
pub fn enabled() -> bool {
    env_enabled() || crate::profile::enabled()
}

/// One timed phase of a network frame; [`Drop`] records it.
#[must_use = "the phase is recorded on Drop — keep the scope alive across the call"]
pub struct PhaseScope {
    phase: usize,
    started: Option<Instant>,
}

impl Drop for PhaseScope {
    fn drop(&mut self) {
        let Some(started) = self.started else {
            return;
        };
        let elapsed = started.elapsed().as_nanos() as u64;

        COUNTS[self.phase].fetch_add(1, Ordering::Relaxed);
        TOTALS[self.phase].fetch_add(elapsed, Ordering::Relaxed);
        MAXES[self.phase].fetch_max(elapsed, Ordering::Relaxed);
    }
}

/// Starts timing a phase; a disabled probe records nothing and reads no clock.
pub fn phase(phase: Phase) -> PhaseScope {
    PhaseScope {
        phase: phase as usize,
        started: enabled().then(Instant::now),
    }
}

/// Counts one drawn network frame and returns its ordinal (1-based).
pub fn note_frame() -> u64 {
    if !enabled() {
        return 0;
    }

    let now = system_ns();
    let _ = FIRST_FRAME_NS.compare_exchange(0, now, Ordering::Relaxed, Ordering::Relaxed);
    LAST_FRAME_NS.store(now, Ordering::Relaxed);

    FRAMES.fetch_add(1, Ordering::Relaxed) + 1
}

fn system_ns() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();

    START.get_or_init(Instant::now).elapsed().as_nanos() as u64
}

/// The measured phases of the session.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NetFrameStats {
    /// Number of counted frames.
    pub frames: u64,
    /// Pump (`wait_next_frame`).
    pub pump: MeterStats,
    /// Simulation step (`App::session_tick`).
    pub tick: MeterStats,
    /// Input poll + draw + present (`FrameSink::render`).
    pub render: MeterStats,
    /// Outgoing broadcast + packet 01.
    pub send: MeterStats,
    /// The final upload/blit inside `render` (`SdlWindow::present`).
    pub present: MeterStats,
    /// Wall time from the first to the last counted frame, nanoseconds.
    pub elapsed_ns: u64,
}

impl NetFrameStats {
    /// Measured drawing rate, frames per second (`0.0` without two frames).
    pub(crate) fn fps(&self) -> f64 {
        if self.frames < 2 || self.elapsed_ns == 0 {
            return 0.0;
        }
        1e9 * (self.frames - 1) as f64 / self.elapsed_ns as f64
    }

    /// Average wall period between counted frames, milliseconds.
    pub(crate) fn frame_ms(&self) -> f64 {
        if self.frames < 2 {
            return 0.0;
        }
        self.elapsed_ns as f64 / (self.frames - 1) as f64 / 1_000_000.0
    }

    /// Average work of one frame (tick + render + send), milliseconds.
    pub(crate) fn work_ms(&self) -> f64 {
        self.tick.avg_ms() + self.render.avg_ms() + self.send.avg_ms()
    }
}

fn stats(index: usize) -> MeterStats {
    MeterStats {
        count: COUNTS[index].load(Ordering::Relaxed),
        total_ns: TOTALS[index].load(Ordering::Relaxed),
        max_ns: MAXES[index].load(Ordering::Relaxed),
        over_budget: 0,
    }
}

/// Snapshot of the probe counters.
pub fn snapshot() -> NetFrameStats {
    let first = FIRST_FRAME_NS.load(Ordering::Relaxed);
    let last = LAST_FRAME_NS.load(Ordering::Relaxed);

    NetFrameStats {
        frames: FRAMES.load(Ordering::Relaxed),
        pump: stats(Phase::Pump as usize),
        tick: stats(Phase::Tick as usize),
        render: stats(Phase::Render as usize),
        send: stats(Phase::Send as usize),
        present: stats(Phase::Present as usize),
        elapsed_ns: last.saturating_sub(first),
    }
}

/// Resets the counters (tests and repeated runs in one process).
#[allow(dead_code)]
pub fn reset() {
    for index in 0..PHASES {
        COUNTS[index].store(0, Ordering::Relaxed);
        TOTALS[index].store(0, Ordering::Relaxed);
        MAXES[index].store(0, Ordering::Relaxed);
    }
    FRAMES.store(0, Ordering::Relaxed);
    FIRST_FRAME_NS.store(0, Ordering::Relaxed);
    LAST_FRAME_NS.store(0, Ordering::Relaxed);
}

/// One `NETPROF:` line for the game log.
pub fn summary() -> String {
    let stats = snapshot();

    format!(
        "NETPROF: frames={} elapsed={:.2}s fps={:.1} frame_avg={:.2}ms work_avg={:.2}ms \
         pump_avg={} tick_avg={} render_avg={} present_avg={} send_avg={} tick_max={} render_max={}",
        stats.frames,
        stats.elapsed_ns as f64 / 1e9,
        stats.fps(),
        stats.frame_ms(),
        stats.work_ms(),
        format_ns(stats.pump.avg_ns()),
        format_ns(stats.tick.avg_ns()),
        format_ns(stats.render.avg_ns()),
        format_ns(stats.present.avg_ns()),
        format_ns(stats.send.avg_ns()),
        format_ns(stats.tick.max_ns),
        format_ns(stats.render.max_ns),
    )
}

#[cfg(test)]
#[path = "perf_tests.rs"]
mod tests;
