//! Optional Tracy profiler instrumentation (feature `profile-tracy`).
//!
//! The owner's tooling decision (`max-brh-docs/development/profiling.md`):
//! profiling is instrumentation only. A hot path calls [`crate::tracy_zone!`] or
//! [`crate::tracy_frame!`] instead of `tracy-client` directly, so that
//!
//! * **without** the feature every wrapper expands to nothing: the default
//!   build links no profiler, does no clock read and no socket call, and the
//!   simulation/determinism behavior is bit-for-bit the old one;
//! * **with** the feature the client still starts only when the run asks for
//!   it (`--tracy` or `MAXBRH_TRACY=1`), so a normal build never opens the
//!   Tracy listen socket.
//!
//! Zones are observation only: they read no simulation field and write none.
//! `snapshot_bytes`, the packet CRC and the golden frames cannot see them
//! (`max-brh-docs/development/profiling.md`, "the profile does not change
//! behavior").
//!
//! # Which path gets a zone
//!
//! `max_core` (rules): `GameUniverse::tick`, `GameState::tick`,
//! `GameState::process_orders`, `GameState::check_reactions`, the AI task
//! manager (`execute_reminders`, `check_computer_reactions`,
//! `find_task_for_unit`, turn begin/end) and the 45/52 barrier steppers.
//! `max_app` (presentation): `App::tick`, `update_visual_units`,
//! `render_frame_1_1`, `render_frame_hd`, `present`, with one `tracy_frame!`
//! marker per loop iteration in the main loop.
//! `max_render` (output layer): `canvas.frame` / `canvas.upload` /
//! `canvas.skip` / `canvas.blit` / `canvas.present` on the `aa = Off` Canvas
//! path, and `gpu.frame` / `gpu.swapchain` / `gpu.upload` / `gpu.fxaa` /
//! `gpu.smaa.{edge,blend,neighbor}` / `gpu.blit` / `gpu.submit` on the GPU
//! anti-aliasing path. Those time the CPU side of each pass (recording and
//! submission); SDL3 exposes no GPU timestamp queries, so the GPU time of the
//! passes is measured by `gpu_aa --bench` and outside counters — see
//! `max-brh-docs/development/profiling.md`, "GPU load of the presentation".
//!
//! # Usage
//!
//! ```ignore
//! use crate::{tracy_frame, tracy_zone};
//!
//! pub fn tick(&mut self) {
//!     tracy_zone!("GameState::tick");
//!     // ... the body ...
//! } // the zone closes when the guard is dropped, including on an early return
//!
//! loop {
//!     // ... one frame ...
//!     tracy_frame!();
//! }
//! ```
//!
//! One zone per block: the macro binds a guard in the current block, so a
//! second invocation in the same block would keep the first span open until the
//! end of that block (nested functions are fine — they have their own scopes).
//!
//! # Implementation
//!
//! A single implementation lives here (the lowest layer that has hot paths) and
//! `max_app` re-uses these macros. `max_app`'s `profile-tracy` feature forwards
//! to `max_core/profile-tracy`, so both crates are instrumented by one flag and
//! one client. The client itself is the process-global Tracy client: starting it
//! twice is a no-op.

/// Starts the Tracy client of the current process.
///
/// Called from the client entry point when `--tracy` or `MAXBRH_TRACY` asked for
/// a profile. Returns `true` when the profiler is compiled in and running;
/// `false` in a build without the `profile-tracy` feature (the caller reports
/// the flag as unavailable instead of failing).
///
/// Repeated calls are a no-op: the underlying client is started once and its
/// handle is kept for the whole process (dropping every handle shuts the client
/// down and discards the trace).
pub fn start() -> bool {
    #[cfg(feature = "profile-tracy")]
    {
        static STARTED: std::sync::OnceLock<()> = std::sync::OnceLock::new();

        STARTED.get_or_init(|| {
            // The handle has to outlive every zone: `Client` shuts the client down
            // on the last drop. Leaking one handle keeps the trace alive until the
            // process exits (with `flush-on-exit` off the trace ends there).
            std::mem::forget(tracy_client::Client::start());
        });

        true
    }

    #[cfg(not(feature = "profile-tracy"))]
    {
        false
    }
}

/// Whether the instrumentation is compiled in (`profile-tracy`).
///
/// The client still has to be started by [`start`], so this is "a zone would do
/// something", not "a trace is being collected".
pub fn is_compiled() -> bool {
    cfg!(feature = "profile-tracy")
}

/// Whether a Tracy server is attached to the running client.
///
/// `false` without the feature, before [`start`] and while Tracy.exe is not
/// connected (`ondemand`: nothing is collected until it is).
pub fn is_connected() -> bool {
    #[cfg(feature = "profile-tracy")]
    {
        tracy_client::Client::is_connected()
    }

    #[cfg(not(feature = "profile-tracy"))]
    {
        false
    }
}

/// Re-export of `tracy_client::span_location!`: the per-call-site
/// `&'static SpanLocation` that [`crate::tracy_zone!`] hands to [`begin`].
///
/// The location carries the zone name, function, file and line, so every call
/// site pays for its own static record instead of allocating a string.
#[cfg(feature = "profile-tracy")]
pub use tracy_client::span_location;

/// Opens a zone at `location` and returns its guard; `None` while the client is
/// not running (no `--tracy`), so a profiling build pays one atomic load per
/// zone.
///
/// The guard has to stay alive until the end of the measured region — that is
/// what [`crate::tracy_zone!`] does; the zone closes on drop, including an early
/// `return`.
#[cfg(feature = "profile-tracy")]
pub fn begin(location: &'static tracy_client::SpanLocation) -> Option<tracy_client::Span> {
    tracy_client::Client::running().map(|client| client.span(location, 0))
}

/// Ends the current continuous frame (Tracy's `frame_mark`); no-op while the
/// client is not running.
pub fn frame() {
    #[cfg(feature = "profile-tracy")]
    {
        if let Some(client) = tracy_client::Client::running() {
            client.frame_mark();
        }
    }
}

/// Opens a named zone for the rest of the enclosing block.
///
/// Without the feature it expands to nothing at all (the argument is a literal,
/// so nothing is evaluated). With the feature it is a `client.span(...)` guard;
/// the zone closes on drop, including an early `return` from the function.
#[cfg(feature = "profile-tracy")]
#[macro_export]
macro_rules! tracy_zone {
    ($name:literal) => {
        let _tracy_zone = $crate::tracy::begin($crate::tracy::span_location!($name));
    };
}

/// No-op form of [`crate::tracy_zone!`] for a build without `profile-tracy`.
#[cfg(not(feature = "profile-tracy"))]
#[macro_export]
macro_rules! tracy_zone {
    ($name:literal) => {};
}

/// Marks the end of one continuous frame in the Tracy frame graph.
///
/// Without the feature it expands to nothing.
#[macro_export]
macro_rules! tracy_frame {
    () => {
        $crate::tracy::frame();
    };
}

#[cfg(test)]
#[path = "tracy_tests.rs"]
mod tests;
