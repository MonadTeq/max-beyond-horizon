//! R7 presentation benchmark: how long one HD frame takes and how much VRAM the
//! remaster layers hold (`docs/development/remaster-hd.md` §R7).
//!
//! Headless and presentation-only: the match is started exactly like the QA
//! driver / `soak_headless`, the frames are rendered through
//! [`max_app::App::render_frame_hd`] and timed. Nothing here touches the
//! simulation state, so the run can be compared with `r0-measurements.md` §1.3
//! (the pixel-perfect renderer at `S = 1`/`S = 2`/`S = 4`).
//!
//! ```sh
//! cargo run -p max_app --no-default-features --release --example hd_frame_bench -- \
//!     --scale 2 --frames 30 --steps 120
//! ```
//!
//! Output (stdout):
//!
//! * `frame=…` — one line per measured frame (`render_ms`, `bytes`);
//! * `HD-BENCH …` — the summary: median/mean frame time, the implied fps, the
//!   ratio to the 60 Hz budget (16.67 ms) and the VRAM accounting;
//! * `HD-BENCH VRAM … ok|OVER` — the quota gate of the scale (R0 §2.1);
//! * `HD-BENCH frame …` — the render frame of the scale.
//!
//! Anti-aliasing is **not** measured here: it is a GPU pass of the output layer
//! (`gpu-aa-design.md`), and this benchmark is headless. The frame it times is
//! the same whatever `aa` is.
//!
//! Optional Tracy trace: a `--features profile-tracy` build with
//! `MAXBRH_TRACY=1` starts the client, so the same frames show up in Tracy as
//! `render_frame_hd` zones and frame marks (`development/profiling.md`). Without
//! the variable the benchmark is unchanged.
//!
//! The measurement machine of R0 is a release build; a debug build is roughly
//! an order of magnitude slower and is only useful for the VRAM part.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use max_app::hd::{vram_quota, HdPresenter};
use max_app::local::{LocalPhase, LocalSetup};
use max_app::{App, AppConfig, AppMode};
use max_core::enums::{PlayMode, TeamClan, VictoryType};
use max_core::team::TeamKind;
use max_core::tracy_frame;
use max_render::render_scale::RenderScale;

const USAGE: &str = "\
Использование: hd_frame_bench [опции]

  --scale 2|4          кратность HD (по умолчанию 2)
  --frames N           измеряемых кадров (по умолчанию 30)
  --steps N            тиков симуляции перед первым кадром (по умолчанию 120)
  --data-dir DIR       каталог MAX.RES/COLOR.PAL/.WRL (по умолчанию <repo>/origins/max-original)
  --remaster-dir DIR   каталог HD-ассетов (по умолчанию <repo>/game-client/target/remaster)
  -h, --help           эта справка

Переменные окружения:
  MAXBRH_TRACY=1       Tracy-клиент (только сборка с feature profile-tracy)
";

/// Parsed arguments.
struct Options {
    scale: RenderScale,
    frames: u32,
    steps: u32,
    data_dir: PathBuf,
    remaster_dir: PathBuf,
}

impl Default for Options {
    fn default() -> Self {
        let root = repository_root();
        let data_dir = root
            .as_ref()
            .map(|root| root.join("origins/max-original"))
            .unwrap_or_else(|| PathBuf::from("origins/max-original"));

        Self {
            scale: RenderScale::Hd2,
            frames: 30,
            steps: 120,
            remaster_dir: max_app::default_remaster_root(root.as_deref()),
            data_dir,
        }
    }
}

fn repository_root() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;

    for candidate in [cwd.clone(), cwd.join("..")] {
        let candidate = candidate.canonicalize().unwrap_or(candidate);
        if candidate.join("game-client").is_dir() && candidate.join("origins/max-original").is_dir()
        {
            return Some(candidate);
        }
    }

    None
}

fn parse_args() -> Result<Option<Options>, String> {
    let mut options = Options::default();
    let mut args = std::env::args().skip(1);

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                return Ok(None);
            }
            "--scale" => {
                let value: u32 = args
                    .next()
                    .ok_or("--scale требует число")?
                    .parse()
                    .map_err(|_| "--scale: ожидалась кратность 2 или 4".to_string())?;
                options.scale = RenderScale::from_scale(value)
                    .filter(|scale| scale.is_hd())
                    .ok_or_else(|| format!("--scale: ожидалось 2 или 4, получено {value}"))?;
            }

            "--frames" => {
                options.frames = args
                    .next()
                    .ok_or("--frames требует число")?
                    .parse()
                    .map_err(|_| "--frames: ожидалось число".to_string())?;
            }
            "--steps" => {
                options.steps = args
                    .next()
                    .ok_or("--steps требует число")?
                    .parse()
                    .map_err(|_| "--steps: ожидалось число".to_string())?;
            }
            "--data-dir" => {
                options.data_dir = PathBuf::from(args.next().ok_or("--data-dir требует каталог")?);
            }
            "--remaster-dir" => {
                options.remaster_dir =
                    PathBuf::from(args.next().ok_or("--remaster-dir требует каталог")?);
            }
            other => return Err(format!("неизвестная опция {other}")),
        }
    }

    Ok(Some(options))
}

/// One human (RED) against one computer (GREEN) on a fixed planet/seed — the
/// same scene as the QA and presentation gates.
fn setup() -> LocalSetup {
    LocalSetup {
        player_name: "Bench".to_string(),
        world: 5,
        opponent: 2,
        timer: 0,
        endturn: 0,
        play_mode: PlayMode::TurnBased,
        start_gold: 150,
        raw: 1,
        fuel: 1,
        gold: 1,
        derelicts: 0,
        victory_type: VictoryType::Duration,
        victory_limit: 50,
        team_types: [
            TeamKind::Player,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
        team_drivers: std::array::from_fn(|_| None),
        team_clans: [TeamClan::Random; 4],
        hot_seat: false,
        seed: 7,
        start_positions: [None; 4],
        team_loadouts: std::array::from_fn(|_| None),
        team_gold: [None; 4],
        team_upgrades: std::array::from_fn(|_| None),
        team_gold_spent: [None; 4],
        qa_all_ai: false,
    }
}

fn started_app(data_dir: &Path) -> Result<App, String> {
    if !data_dir.join("MAX.RES").is_file() {
        return Err(format!(
            "нет данных игры: {}\\MAX.RES (нужен origins/max-original)",
            data_dir.display()
        ));
    }

    let config = AppConfig::default()
        .with_data_dir(data_dir)
        .with_mode(AppMode::Ui);
    let mut app = App::new(config);

    app.init_assets()
        .map_err(|error| format!("init_assets: {error:#}"))?;
    app.start_local_game(&setup())
        .map_err(|error| format!("start_local_game: {error}"))?;

    // Landing/AI phases until the human turn (`local_update(0.0)` ticks them
    // without advancing the visual clock).
    for _ in 0..900 {
        if app.local().map(|local| local.phase) == Some(LocalPhase::PlayerTurn) {
            break;
        }
        if app.local().is_none_or(|local| local.finished()) {
            return Err("local game finished before the player turn".to_string());
        }
        app.local_update(0.0);
    }

    Ok(app)
}

/// Starts the Tracy client when the environment asks for it (`MAXBRH_TRACY=1`,
/// the same switch as the client's `--tracy`): a `profile-tracy` build then
/// records `render_frame_hd` zones and one frame mark per measured frame
/// (`docs/development/profiling.md`, "the bench and the profile").
///
/// A build without the feature, or a run without the variable, is unchanged:
/// the benchmark stays the CPU frame timer of R7.
fn start_tracy() {
    let requested = std::env::var("MAXBRH_TRACY")
        .map(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
        .unwrap_or(false);

    if !requested {
        return;
    }

    if max_app::tracy::start() {
        println!("hd_frame_bench: TRACY клиент запущен — Tracy.exe запишет кадры");
    } else {
        println!(
            "hd_frame_bench: TRACY недоступен (сборка без profile-tracy): \
             соберите --features profile-tracy"
        );
    }
}

fn median(mut samples: Vec<f64>) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }

    samples.sort_by(f64::total_cmp);
    let mid = samples.len() / 2;

    if samples.len().is_multiple_of(2) {
        (samples[mid - 1] + samples[mid]) / 2.0
    } else {
        samples[mid]
    }
}

fn main() -> ExitCode {
    let options = match parse_args() {
        Ok(Some(options)) => options,
        Ok(None) => return ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("hd_frame_bench: {error}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };

    start_tracy();

    let mut app = match started_app(&options.data_dir) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("hd_frame_bench: {error}");
            return ExitCode::FAILURE;
        }
    };

    let Some(assets) = app.assets() else {
        eprintln!("hd_frame_bench: ассеты не загрузились");
        return ExitCode::FAILURE;
    };
    let mut hd = HdPresenter::load(assets, options.scale, &options.remaster_dir);
    let stats = hd.stats();
    let scale_factor = options.scale.scale();

    println!(
        "hd_frame_bench: scale={} frame={}x{} frames={} steps={} data={} remaster={}",
        options.scale.label(),
        640 * scale_factor,
        480 * scale_factor,
        options.frames,
        options.steps,
        options.data_dir.display(),
        options.remaster_dir.display()
    );
    println!(
        "hd_frame_bench: HD assets tiles={} sprites={} shadows={} chrome={} fonts={} vram={:.1} MiB",
        stats.hd_tiles,
        stats.hd_sprites,
        stats.hd_shadows,
        stats.hd_chrome,
        stats.hd_fonts,
        stats.total_mib()
    );

    for _ in 0..options.steps {
        app.local_update(max_app::SIMULATION_DT);
    }

    // Warm-up frame: the first frame pays for the buffers/palette LUTs.
    let warm = app.render_frame_hd(&mut hd);
    println!(
        "hd_frame_bench: warmup {}x{} bytes={}",
        warm.width(),
        warm.height(),
        warm.pixels().len()
    );
    assert_eq!(
        (warm.width(), warm.height()),
        (640 * scale_factor, 480 * scale_factor),
        "the HD frame is the logical frame times S"
    );

    let mut samples = Vec::with_capacity(options.frames as usize);
    let mut last_bytes = 0usize;

    for frame in 0..options.frames {
        let started = Instant::now();
        let buffer = app.render_frame_hd(&mut hd);
        let elapsed = started.elapsed().as_secs_f64() * 1000.0;

        last_bytes = buffer.pixels().len();
        samples.push(elapsed);
        // One Tracy frame per measured frame (no-op without `profile-tracy`).
        tracy_frame!();
        println!("frame={frame} render_ms={elapsed:.2} bytes={last_bytes}");
    }

    let median_ms = median(samples.clone());
    let mean_ms = if samples.is_empty() {
        0.0
    } else {
        samples.iter().sum::<f64>() / samples.len() as f64
    };
    let budget_ms = 1000.0 / 60.0;
    let fps = if median_ms > 0.0 {
        1000.0 / median_ms
    } else {
        0.0
    };

    println!(
        "HD-BENCH median_ms={median_ms:.2} mean_ms={mean_ms:.2} fps={fps:.1} \
         budget60={:.1}% frame_bytes={last_bytes}",
        median_ms / budget_ms * 100.0
    );
    println!(
        "HD-BENCH frame={}x{} render_median_ms={median_ms:.2}",
        640 * scale_factor,
        480 * scale_factor
    );

    let stats = hd.stats();
    let quota = vram_quota(options.scale);
    let over = stats.total_bytes() > quota;

    println!(
        "HD-BENCH VRAM bytes={} quota={} mib={:.1} cache_bytes={} substituted={} {}",
        stats.total_bytes(),
        quota,
        stats.total_mib(),
        stats.cache_bytes,
        stats.substituted(),
        if over { "OVER" } else { "ok" }
    );

    if over {
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}
