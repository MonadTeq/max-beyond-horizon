//! Manual gate of the GPU anti-aliasing and factory-light glow passes and the
//! performance bench (`docs/development/gpu-aa-design.md`,
//! `bloom-design.md`, `profiling.md`).
//!
//! `nextest` runs headless and without a device, so the shader passes themselves
//! cannot be part of the automated suite: this example is the **synthetic test**
//! of the gate. It draws hard-edged geometry at the render resolution of `S = 2`
//! (1-pixel stripes, a 45° line, a circle, flat colour blocks) and a synthetic
//! factory (2×2/4×4 light blocks of the two emissive colours, smoke-grey blocks
//! and a large warm block of the body-duplicate colour), presents it through
//! [`max_render::SdlWindow`] and toggles the modes with `F`/`G`:
//!
//! * `off` — the frame is uploaded by the Canvas path when the glow is off too,
//!   every edge is a hard black/white step and every flat block keeps its exact
//!   colour;
//! * `fxaa` — one GPU pass: the edges get intermediate grey levels, the flat
//!   blocks and the 1-pixel stripe pattern stay as they are;
//! * `smaa` — three GPU passes (edge detection, blending weights, neighborhood
//!   blending) with the reference `AreaTex`/`SearchTex` LUTs;
//! * `bloom` (`G`) — seven extra GPU passes around the AA chain: the two
//!   emissive masks at a quarter of the frame (factory lights + fuel strip, and
//!   the explosion/muzzle flashes), the two Gaussian blur pairs and the additive
//!   composite. Only the emissive blocks gain a halo: the smoke blocks, the flat
//!   areas and the background must stay untouched. `I`/`R` cycle the base
//!   strength and the base radius of `bloom-design.md` §4.
//!
//! Exit codes: `0` when every requested frame was presented (the whole GPU path
//! ran), `1` when the device, the shaders or the swapchain could not be used.
//!
//! # Frame A/B (mask regions)
//!
//! `--ab` runs the pixel gate of `bloom-design.md` §6 on the synthetic frame, or
//! on a real captured frame with `--frame <P6 PPM>` (the frame must be
//! `640·S × 480·S`). It checks that no colour-test hit outside its mask region
//! becomes a seed (the UI that used to glow), then presents the frame with the
//! glow off and on and requires **0** changed pixels outside the target zones
//! widened by the Gaussian support of their chain, and **0** darker pixels.
//!
//! # Performance bench
//!
//! `--bench` measures the output paths at `S = 2` and `S = 4`: the GPU reference
//! (upload + blit, no pass), FXAA (one pass), SMAA (three passes) and the glow
//! chain (seven passes) — alone, on top of FXAA and on top of SMAA. Every frame is
//! submitted with a fence and the CPU waits for it, and the swapchain runs with
//! `PresentMode::Immediate`, so the measured frame time is the real GPU + submit
//! cost, not the display refresh. A pass cost is the frame time difference to the
//! same cell without it; the numbers are fixed in
//! `docs/development/profiling.md` (the glow gate is ≤ 0.5 ms at `S = 4`).
//!
//! ```sh
//! cargo run -p max_render --features sdl-from-source --example gpu_aa -- --frames 90
//! cargo run -p max_render --features sdl-from-source --example gpu_aa -- --aa smaa --bloom on
//! cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- --bench
//! # A/B of the glow: the same frame with and without it
//! cargo run -p max_render --features sdl-from-source --example gpu_aa -- --aa smaa --dump aa.ppm
//! cargo run -p max_render --features sdl-from-source --example gpu_aa -- --aa smaa --bloom on --dump bloom.ppm
//! # the same frame through the historical Canvas path, for the visual diff:
//! cargo run -p max_render --features sdl-from-source --example gpu_aa -- --aa off
//! # the mask-region A/B on the synthetic frame and on a real captured frame:
//! cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- --ab --scale 2
//! cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- --ab --scale 2 --frame real.ppm
//! # interactive: omit --frames, `F` toggles AA, `G` the glow, `I`/`R` its strength/radius
//! ```
//!
//! # Layout
//!
//! The example is split by concern into private child modules (HR-2.2): `args`
//! parses the command line, `frame` draws the synthetic gate frame and reads or
//! writes PPM frames, `gate` is the A/B mask gate, `bench` the performance bench
//! and `present` the present/toggle loop.

mod args;
mod bench;
mod frame;
mod gate;
mod present;

use max_render::gpu_adapter::{GpuAdapterClass, GpuAdapters};
use max_render::render_scale::RenderScale;

use self::frame::{frame_source, synthetic_frame, write_ppm};

/// Logical frame size of the client (`S = 2` → a 1280×960 render frame).
const FRAME_WIDTH: u32 = 640;
const FRAME_HEIGHT: u32 = 480;
/// Presentation scale of the interactive probe.
const SCALE: RenderScale = RenderScale::Hd2;
/// Frames measured per bench cell after the warm-up.
const BENCH_FRAMES: u32 = 20;
/// Warm-up frames of a bench cell (device upload, pipeline cache, first frames).
const BENCH_WARMUP: u32 = 10;
/// AA chains recorded per measured frame: the chain cost is measured against the
/// upload of the same frame, so the GPU pass time is not lost in the upload.
const BENCH_REPEATS: u32 = 64;

fn main() {
    let options = match args::Options::parse(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("gpu_aa: {error}");

            std::process::exit(2);
        }
    };

    let result = if options.frame_ab {
        gate::run_frame_ab(
            options.frame_path.as_deref(),
            options.adapter,
            options.scale,
        )
    } else if options.bench {
        bench::run_bench()
    } else if let Some(path) = options.dump.as_deref() {
        present::run_dump(
            path,
            options.aa,
            options.bloom,
            options.adapter,
            options.scale,
            options.frame_path.as_deref(),
        )
    } else {
        present::run(
            options.frames,
            options.aa,
            options.bloom,
            options.adapter,
            options.scale,
            options.frame_path.as_deref(),
        )
    };

    if let Err(error) = result {
        eprintln!("gpu_aa: {error}");

        std::process::exit(1);
    }
}

/// Prints the probed adapter names of both classes.
fn print_adapters(adapters: &GpuAdapters, selected: GpuAdapterClass) {
    if adapters.is_empty() {
        println!("gpu_aa: адаптеры Vulkan не найдены");

        return;
    }

    for class in GpuAdapterClass::ALL {
        let name = adapters
            .name_of(class)
            .unwrap_or("<нет адаптера этого класса>");
        let marker = if class == selected {
            " (выбран)"
        } else {
            ""
        };

        println!("gpu_aa: адаптер {} = {name}{marker}", class.label());
    }
}
