//! Widescreen (W1) CPU frame cost: the native 640×480 frame versus the wide
//! 854×480 (16:9) and 1120×480 (21:9) frames of an in-game match.
//!
//! This is the HR-5.3 measurement of `docs/graphics/widescreen-and-filter-design.md`
//! §F1 (risk 4: more visible tiles = more map-tile draws per frame). It renders
//! the real in-game frame (`App::render_frame`) on a real match with the real
//! game data — the same route the client's 1:1 frame takes — and reports the
//! per-frame CPU time and the drawn tile count.
//!
//! ```sh
//! cargo run --release -p max_app --example widescreen_bench
//! ```
//!
//! The render frame itself is the only thing measured; presentation (the
//! swapchain blit), the simulation and the input are not part of the loop.

use std::path::{Path, PathBuf};
use std::time::Instant;

use max_app::{App, AppConfig, NewGameConfig};
use max_render::widescreen::WideLayout;

/// Frames discarded before the timed loop (cache warm-up, first-touch pages).
const WARMUP: usize = 30;
/// Timed frames per layout.
const FRAMES: usize = 200;

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

/// Median/average/min/max of the per-frame render time in milliseconds.
///
/// With `dump_dir` the last rendered frame of the layout is saved there as a
/// PNG (the visual A/B of the wide chrome; not part of the timing loop).
fn measure(label: &str, layout: WideLayout, dump_dir: Option<&Path>) {
    let config = AppConfig {
        max_res: repo_path("origins/max-original/MAX.RES"),
        color_pal: repo_path("origins/max-original/COLOR.PAL"),
        patches_res: repo_path("tests/fixtures/assets/PATCHES.RES"),
        ..Default::default()
    };

    let mut app = App::new(config);

    if let Err(error) = app.init_assets() {
        eprintln!("{label}: assets: {error}");
        return;
    }

    if let Err(error) = app.new_game(&NewGameConfig::p2_reference()) {
        eprintln!("{label}: new_game: {error}");
        return;
    }

    app.set_wide_layout(layout);
    let (frame_width, frame_height) = layout.frame_size();
    let (map_width, map_height) = (layout.map_rect().width, layout.map_rect().height);

    for _ in 0..WARMUP {
        let _ = app.render_frame();
    }

    let mut samples = Vec::with_capacity(FRAMES);
    let mut tiles = 0;
    let mut tiles_sum = 0u64;
    let mut last_frame = None;

    for _ in 0..FRAMES {
        let started = Instant::now();
        let (frame, stats) = app.render_frame_with_stats();
        let elapsed = started.elapsed().as_secs_f64() * 1000.0;

        debug_assert_eq!((frame.width(), frame.height()), (frame_width, frame_height));
        tiles = stats.map_tiles;
        tiles_sum += stats.map_tiles as u64;
        samples.push(elapsed);
        last_frame = Some(frame);
    }

    if let (Some(dir), Some(frame)) = (dump_dir, last_frame.as_ref()) {
        let _ = std::fs::create_dir_all(dir);
        let image =
            max_app::qa::png::Image::from_rgba(frame.width(), frame.height(), frame.pixels());
        let path = dir.join(format!("widescreen-{}.png", label.replace(':', "x")));

        if let Err(error) = max_app::qa::png::write(&path, &image) {
            eprintln!("{label}: cannot write {}: {error}", path.display());
        }
    }

    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let average = samples.iter().sum::<f64>() / samples.len() as f64;
    let median = samples[samples.len() / 2];
    let min = samples[0];
    let max = samples[samples.len() - 1];

    println!(
        "{label:<8} frame={frame_width}x{frame_height} map={map_width}x{map_height} \
         tiles_last={tiles} tiles_avg={:.1} avg={average:.3} ms median={median:.3} ms \
         min={min:.3} ms max={max:.3} ms ({:.1} fps)",
        tiles_sum as f64 / FRAMES as f64,
        1000.0 / average.max(f64::EPSILON)
    );
}

fn main() {
    let dump_dir = std::env::args().nth(1).map(PathBuf::from);
    let dump = dump_dir.as_deref();

    // The same default 16:9 / 21:9 W1 layouts the design table names.
    measure("native", WideLayout::native(), dump);
    measure("16:9", WideLayout::for_aspect(1920, 1080), dump);
    measure("21:9", WideLayout::for_aspect(2520, 1080), dump);
}
