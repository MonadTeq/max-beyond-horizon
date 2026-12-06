//! QA layer 2: interpreter for `.qa` scripts (in-process UI driver without SDL).
//!
//! ```sh
//! cargo run -p max_app --example qa_run -- <script.qa> <out_dir>
//! cargo run -p max_app --example qa_run -- ../qa/scripts/sp-full.qa ../qa/out/sp-full \
//!     --data-dir ../origins/max-original --assets-dir ../assets
//! cargo run -p max_app --example qa_run --features telemetry -- \
//!     ../qa/scripts/sp-full.qa ../qa/out/sp-full --debug-trace --metrics-endpoint 7070
//! ```
//!
//! Writes into `<out_dir>`:
//!
//! * `log.txt` — every step, the actual state after the asserts, the result;
//! * `<name>.png` — frames of `shot` commands (640×480, the original window);
//! * `*.mxs` — containers of `save` commands.
//!
//! Telemetry (`--debug-trace`, Ar9): installs the OTLP exporter stack and keeps
//! its guard for the whole run, so every span and metric of the scenario is
//! flushed before the process exits. The stack exists only in a `telemetry`
//! build; without the feature the flags warn and the run continues as usual.
//! Observation only — the scenario state and its CRC are untouched.
//!
//! Exit code: `0` — all steps ran, `1` — an `assert`/command failed (the text
//! is printed to stderr and lands in `log.txt`), `2` — invalid arguments.
//!
//! The default data paths come from the repository root (`origins/max-original/`,
//! `assets/`), so the example works both from any directory and in Docker
//! (`-w /src/game-client`).

use std::path::PathBuf;
use std::process::ExitCode;

use max_app::qa::{QaConfig, QaRunner};
use telemetry_session::TelemetrySession;

#[path = "common/telemetry_session.rs"]
mod telemetry_session;

const USAGE: &str = "\
Использование: qa_run <script.qa> <out_dir> [опции]

  --data-dir DIR     каталог MAX.RES/COLOR.PAL/.WRL (по умолчанию <repo>/origins/max-original)
  --assets-dir DIR   каталог PATCHES.RES (по умолчанию <repo>/assets)
  --frame-limit N    предел кадров на wait/end_turn (по умолчанию 40000)
  --max-frames N     бюджет кадров всего сценария, 0 — без предела
                     (по умолчанию 250000; сценарий завершается FAIL
                     строкой «frame budget exceeded»)
  --debug-trace      включить телеметрию (спаны DEBUG + метрики каталога;
                     OTLP только в сборке с feature telemetry, без фичи —
                     предупреждение и обычный прогон). Наблюдение only:
                     snapshot/CRC не меняются
  --metrics-endpoint N
                     порт OTLP HTTP-экспортёра (7070; MAXBRH_OTLP_ENDPOINT
                     задаёт полный адрес). Действует только с --debug-trace
  -h, --help         эта справка
";

/// The command line of a QA run.
struct Cli {
    /// The `.qa` scenario to execute.
    script: PathBuf,
    /// The directory for `log.txt`, frames and saves.
    out_dir: PathBuf,
    /// `--data-dir` override.
    data_dir: Option<PathBuf>,
    /// `--assets-dir` override.
    assets_dir: Option<PathBuf>,
    /// `--frame-limit` override.
    frame_limit: Option<usize>,
    /// `--max-frames` override (the whole scenario).
    max_frames: Option<usize>,
    /// `--debug-trace`: install the telemetry pipeline for this run.
    debug_trace: bool,
    /// `--metrics-endpoint`: OTLP HTTP port ([`max_app::telemetry::DEFAULT_METRICS_PORT`]).
    metrics_endpoint: u16,
}

/// The outcome of parsing `argv`.
enum Parsed {
    /// `-h`/`--help`: print the usage and exit successfully.
    Help,
    /// A complete run request.
    Run(Cli),
}

/// Parses `argv` without touching the process environment, so the tests can
/// drive every flag combination in-process.
fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Parsed, String> {
    let mut script: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut data_dir: Option<PathBuf> = None;
    let mut assets_dir: Option<PathBuf> = None;
    let mut frame_limit: Option<usize> = None;
    let mut max_frames: Option<usize> = None;
    let mut debug_trace = false;
    let mut metrics_endpoint = max_app::telemetry::DEFAULT_METRICS_PORT;

    let mut args = args.into_iter();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Parsed::Help),
            "--data-dir" => match args.next() {
                Some(value) => data_dir = Some(PathBuf::from(value)),
                None => return Err("--data-dir требует каталог".to_owned()),
            },
            "--assets-dir" => match args.next() {
                Some(value) => assets_dir = Some(PathBuf::from(value)),
                None => return Err("--assets-dir требует каталог".to_owned()),
            },
            "--frame-limit" => match args.next().and_then(|value| value.parse().ok()) {
                Some(value) => frame_limit = Some(value),
                None => return Err("--frame-limit требует число".to_owned()),
            },
            "--max-frames" => match args.next().and_then(|value| value.parse().ok()) {
                Some(value) => max_frames = Some(value),
                None => return Err("--max-frames требует число".to_owned()),
            },
            "--debug-trace" => debug_trace = true,
            "--metrics-endpoint" => {
                let value = match args.next() {
                    Some(value) => value,
                    None => return Err("--metrics-endpoint требует порт 1..=65535".to_owned()),
                };

                let port: u32 = value.parse().map_err(|_| {
                    format!("--metrics-endpoint: ожидалось число 1..=65535, получено {value}")
                })?;
                let port = u16::try_from(port).map_err(|_| {
                    format!("--metrics-endpoint должен быть 1..=65535, получено {value}")
                })?;

                if port == 0 {
                    return Err(format!(
                        "--metrics-endpoint должен быть 1..=65535, получено {value}"
                    ));
                }

                metrics_endpoint = port;
            }
            other if other.starts_with('-') => {
                return Err(format!("неизвестная опция {other}"));
            }
            other => {
                if script.is_none() {
                    script = Some(PathBuf::from(other));
                } else if out_dir.is_none() {
                    out_dir = Some(PathBuf::from(other));
                } else {
                    return Err(format!("лишний аргумент «{other}»"));
                }
            }
        }
    }

    let (Some(script), Some(out_dir)) = (script, out_dir) else {
        return Err("нужны <script.qa> и <out_dir>".to_owned());
    };

    Ok(Parsed::Run(Cli {
        script,
        out_dir,
        data_dir,
        assets_dir,
        frame_limit,
        max_frames,
        debug_trace,
        metrics_endpoint,
    }))
}

fn main() -> ExitCode {
    let cli = match parse_args(std::env::args().skip(1)) {
        Ok(Parsed::Help) => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Ok(Parsed::Run(cli)) => cli,
        Err(message) => return usage_error(&message),
    };

    let mut config = QaConfig::new(&cli.out_dir);

    if let Some(dir) = cli.data_dir {
        config = config.with_data_dir(dir);
    }
    if let Some(dir) = cli.assets_dir {
        config = config.with_assets_dir(dir);
    }
    if let Some(limit) = cli.frame_limit {
        config = config.with_frame_limit(limit);
    }
    if let Some(limit) = cli.max_frames {
        config = config.with_max_frames(limit);
    }

    // `MAXBRH_DEBUG_TEXT=1` captures the port's diagnostic lines as well (the
    // same switch the client takes from `--debug-text`); a normal QA run sees the
    // original screens only, exactly like the player.
    max_app::debug_text::set_enabled(max_app::debug_text::env_enabled());

    // The session keeps the exporter guard and the runtime it was initialized
    // on alive until the run returns; the guard flushes before the runtime
    // shuts down.
    let _telemetry = TelemetrySession::start("qa_run", cli.debug_trace, cli.metrics_endpoint);

    let mut runner = match QaRunner::new(config.clone()) {
        Ok(runner) => runner,
        Err(error) => {
            eprintln!("qa_run: {error}");
            return ExitCode::FAILURE;
        }
    };

    println!(
        "qa_run: скрипт={} вывод={} данные={} ассеты={}",
        cli.script.display(),
        config.out_dir.display(),
        config.data_dir.display(),
        config.assets_dir.display()
    );

    let report = runner.run_file(&cli.script);

    let log_path = match report.write_log(&config.out_dir) {
        Ok(path) => path,
        Err(error) => {
            eprintln!("qa_run: {error}");
            return ExitCode::FAILURE;
        }
    };

    println!("qa_run: лог {}", log_path.display());
    println!("qa_run: {}", report.summary());
    println!("qa_run: кадров {}", report.frames);

    for shot in &report.shots {
        println!("  кадр {}", shot.display());
    }

    if report.passed {
        ExitCode::SUCCESS
    } else {
        for failure in &report.failures {
            eprintln!("qa_run: FAIL {failure}");
        }

        eprintln!(
            "qa_run: скрипт {} упал, см. {}",
            cli.script.display(),
            log_path.display()
        );
        ExitCode::FAILURE
    }
}

fn usage_error(message: &str) -> ExitCode {
    eprintln!("qa_run: {message}\n\n{USAGE}");

    ExitCode::from(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Cli, String> {
        match parse_args(args.iter().map(|arg| (*arg).to_owned()))? {
            Parsed::Run(cli) => Ok(cli),
            Parsed::Help => Err("unexpected --help".to_owned()),
        }
    }

    /// The telemetry flags follow the scenario and the output directory; they
    /// do not disturb the positional arguments.
    #[test]
    fn telemetry_flags_parse_after_the_positionals() {
        let cli = parse(&[
            "scenario.qa",
            "out",
            "--debug-trace",
            "--metrics-endpoint",
            "7071",
        ])
        .expect("the telemetry flags parse");

        assert_eq!(cli.script, PathBuf::from("scenario.qa"));
        assert_eq!(cli.out_dir, PathBuf::from("out"));
        assert!(cli.debug_trace);
        assert_eq!(cli.metrics_endpoint, 7071);
    }

    /// A run without `--debug-trace` keeps the default port but exports nothing.
    #[test]
    fn telemetry_is_off_by_default() {
        let cli = parse(&["scenario.qa", "out"]).expect("the positional arguments parse");

        assert!(!cli.debug_trace);
        assert_eq!(
            cli.metrics_endpoint,
            max_app::telemetry::DEFAULT_METRICS_PORT
        );
    }

    /// `--metrics-endpoint` accepts only a real TCP port.
    #[test]
    fn metrics_endpoint_rejects_ports_outside_the_u16_range() {
        for value in ["0", "65536", "-1", "http"] {
            assert!(
                parse(&["scenario.qa", "out", "--metrics-endpoint", value]).is_err(),
                "--metrics-endpoint {value} must be rejected"
            );
        }
    }

    /// A flag without its value is a usage error, not a silent default.
    #[test]
    fn metrics_endpoint_requires_a_value() {
        assert!(parse(&["scenario.qa", "out", "--metrics-endpoint"]).is_err());
    }

    /// The scenario frame budget is optional and defaults to the runner value.
    #[test]
    fn max_frames_flag_parses_and_rejects_non_numbers() {
        let cli = parse(&["scenario.qa", "out"]).expect("the positionals parse");
        assert_eq!(cli.max_frames, None);

        let cli =
            parse(&["scenario.qa", "out", "--max-frames", "1000"]).expect("--max-frames parses");
        assert_eq!(cli.max_frames, Some(1000));

        assert!(parse(&["scenario.qa", "out", "--max-frames"]).is_err());
        assert!(parse(&["scenario.qa", "out", "--max-frames", "many"]).is_err());
    }

    /// Both positional arguments are mandatory.
    #[test]
    fn missing_positionals_are_an_error() {
        assert!(parse(&[]).is_err());
        assert!(parse(&["scenario.qa"]).is_err());
    }
}
