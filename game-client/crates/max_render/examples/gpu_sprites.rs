//! Manual gate of the raw-GPU sprite pass
//! (`docs/graphics/gpu-sprite-pass-design.md` P5/P6/P7).
//!
//! * P5 (default): the integer-zoom A/B — the same unit scene through the CPU
//!   `HdSpriteRenderer` and the GPU `present_sprites` route, compared
//!   byte-for-byte (including the shadow formula and the Quad fallback);
//! * P2 (`--upscale scalefx`): the ScaleFX index-domain gate — the GPU
//!   upscaled frame equals the CPU `scalefx_index` reference byte-for-byte at
//!   the integer zoom and the silhouette (`alpha`) equals the ordinary nearest
//!   reference; the A/B frames land in `qa/out/gpu-sprites-ab/scalefx-s<S>`
//!   (`ordinary.png`, `scalefx.png`, `diff.png`) unless `--png-dir` overrides;
//! * P6 (`--fractional`): the fractional-zoom smoothing gate — the GPU SDF
//!   frame is compared with the ordinary nearest draw and every changed pixel
//!   must lie in the one-source-texel SDF band, while the interior and the
//!   area are preserved; the A/B frames land in `qa/out/gpu-sprites-ab`
//!   (`sdf.png`, `ordinary.png`, `diff.png`) unless `--png-dir DIR` overrides;
//! * P3 (`--fractional --upscale scalefx`): the fractional upscale guard — the
//!   upscaler is a no-op at a fractional zoom, so the GPU frame must equal the
//!   same scene rendered with the upscaler off;
//! * P7 (`--bench`): 100+ units, CPU sprite draw against the GPU sprite pass;
//! * P7 (`--soak N`): present N frames of the pass and check that the resident
//!   GPU sprite caches stay bounded.
//!
//! The example skips without a window/GPU (exit 0) like `gpu_aa`; a real
//! mismatch or a slower GPU bench exits non-zero.
//!
//! ```sh
//! cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- --scale 2
//! cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- --scale 2 --upscale scalefx
//! cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- --scale 2 --fractional --upscale scalefx
//! cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- --scale 2 --fractional --dump sdf.ppm
//! cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- --scale 2 --fractional
//! cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- --scale 2 --bench --samples 30
//! cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- --scale 2 --bench --samples 30 --upscale scalefx
//! cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- --scale 2 --soak 2000
//! cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- --scale 2 --soak 2000 --upscale scalefx
//! ```

#[path = "gpu_sprites/args.rs"]
mod args;
#[path = "gpu_sprites/bench.rs"]
mod bench;
#[path = "gpu_sprites/gate.rs"]
mod gate;
#[path = "gpu_sprites/png.rs"]
mod png;
#[path = "gpu_sprites/scene.rs"]
mod scene;

use args::Options;
use scene::{Scene, LOGICAL_HEIGHT, LOGICAL_WIDTH};

use max_render::bloom::BloomSettings;
use max_render::buffer::{Rgba, RgbaBuffer};
use max_render::gpu_adapter::GpuAdapterClass;
use max_render::gpu_sprites::SpriteUpscale;
use max_render::render_scale::{AaMode, RenderScale};

fn main() {
    let options = match Options::parse(std::env::args().skip(1)) {
        Ok(Some(options)) => options,
        Ok(None) => return,
        Err(error) => {
            eprintln!("gpu_sprites: {error}");

            std::process::exit(2);
        }
    };

    if let Err(error) = run(&options) {
        eprintln!("gpu_sprites: {error}");

        std::process::exit(1);
    }
}

fn run(options: &Options) -> Result<(), Box<dyn std::error::Error>> {
    let zoom = options.zoom.unwrap_or(if options.fractional {
        160
    } else {
        64 * options.scale
    });
    let units = options
        .units
        .unwrap_or(if options.bench { 108 } else { 12 });
    let scale = RenderScale::from_scale(options.scale).expect("the CLI accepts 2 or 4");
    let scene: Scene = Scene::new(scale, zoom, units, options.upscale)
        .map_err(|error| -> Box<dyn std::error::Error> { error.into() })?;

    if options.bench {
        bench::run_bench(options, &scene)
    } else if options.soak > 0 {
        bench::run_soak(options, &scene, options.soak)
    } else if options.fractional {
        gate::run_fractional(options, &scene)
    } else {
        gate::run_integer(options, &scene)
    }
}
