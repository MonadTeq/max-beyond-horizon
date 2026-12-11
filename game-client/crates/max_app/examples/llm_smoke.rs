//! Live LLM smoke: a headless local match with an LLM-led slot against the built-in AI.
//!
//! ```text
//! $env:DEEPSEEK_API_KEY = "sk-..."     # PowerShell; the key never enters a file
//! cargo run -p max_app --no-default-features --features tls --example llm_smoke -- \
//!     --turns 3 --out build/llm-smoke
//! ```
//!
//! What it does:
//!
//! * reads the `llm` section of `settings.jsonc` (the same `SlotProviders` document
//!   the setup screen offers) and keeps it as the match configuration (N11);
//! * starts a local match `GREEN` (computer, `llm.<model>`) vs `BLUE` (computer,
//!   built-in AI); `RED` is the idle human seat the local machine requires — the LLM
//!   replaces the opponent the player would otherwise be;
//! * plays `--turns` rounds at the real 60 Hz frame pace, so the driver's poll-based
//!   deadline is measured like the interactive game measures it;
//! * after every round writes the model, the prompt, the commands, the tokens and the
//!   estimated cost to `llm-smoke.log` (and stdout).
//!
//! The adapter's own worker owns the HTTP call; the application never blocks on it.
//! When the provider refuses, the driver reports `Failed` and the host falls back to
//! `BuiltinForTurn` (§4.5) — the smoke keeps playing and the log says so.
//!
//! Exit code: `0` — at least one LLM-led round ran; `1` — the match did not advance;
//! `2` — arguments/configuration.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use max_app::local::{LocalPhase, LocalSetup};
use max_app::settings::Settings;
use max_app::{App, AppConfig, AppMode};
use max_core::enums::{PlayMode, VictoryType};
use max_core::team::{TeamId, TeamKind};
use max_drivers::DriverReport;

const USAGE: &str = "\
Использование: llm_smoke [опции]

  --turns N        сколько ходов играть (по умолчанию 3)
  --model NAME     модель из секции llm (по умолчанию первая в списке)
  --settings PATH  settings.jsonc (по умолчанию <repo>/settings.jsonc)
  --data-dir DIR   каталог MAX.RES/COLOR.PAL (по умолчанию <repo>/origins/max-original)
  --assets-dir DIR каталог PATCHES.RES (по умолчанию <repo>/tests/fixtures/assets)
  --out DIR        каталог llm-smoke.log (по умолчанию <repo>/build/llm-smoke)
  --world N        планета 0..=23 (по умолчанию 5)
  --seed N         seed генерации карты (по умолчанию 7)
  --dt-ms F        шаг кадра в миллисекундах (по умолчанию 16.667 = 60 Гц)
  -h, --help       эта справка

Ключ: $env:DEEPSEEK_API_KEY (api_key_env из settings.jsonc). Цена (USD/1M токенов)
задаётся LLM_PRICE_INPUT_PER_M / LLM_PRICE_OUTPUT_PER_M.
";

const FRAME_LIMIT: usize = 50_000;
const LLM_TEAM: TeamId = TeamId::GREEN;
const BUILTIN_TEAM: TeamId = TeamId::BLUE;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .to_path_buf()
}

fn main() -> ExitCode {
    let mut turns = 3u32;
    let mut model = None::<String>;
    let mut settings_path = repo_root().join("settings.jsonc");
    let mut data_dir = repo_root().join("origins/max-original");
    let mut assets_dir = repo_root().join("tests/fixtures/assets");
    let mut out_dir = repo_root().join("build/llm-smoke");
    let mut world = 5i64;
    let mut seed = 7u32;
    let mut dt_ms = 1000.0f32 / 60.0;

    let mut args = std::env::args().skip(1);

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "--turns" => match args.next().and_then(|value| value.parse().ok()) {
                Some(value) if value > 0 => turns = value,
                _ => return usage_error("--turns требует число > 0"),
            },
            "--model" => match args.next() {
                Some(value) => model = Some(value),
                None => return usage_error("--model требует имя модели"),
            },
            "--settings" => match args.next() {
                Some(value) => settings_path = PathBuf::from(value),
                None => return usage_error("--settings требует путь"),
            },
            "--data-dir" => match args.next() {
                Some(value) => data_dir = PathBuf::from(value),
                None => return usage_error("--data-dir требует каталог"),
            },
            "--assets-dir" => match args.next() {
                Some(value) => assets_dir = PathBuf::from(value),
                None => return usage_error("--assets-dir требует каталог"),
            },
            "--out" => match args.next() {
                Some(value) => out_dir = PathBuf::from(value),
                None => return usage_error("--out требует каталог"),
            },
            "--world" => match args.next().and_then(|value| value.parse().ok()) {
                Some(value) if (0..=23).contains(&value) => world = value,
                _ => return usage_error("--world требует число 0..=23"),
            },
            "--seed" => match args.next().and_then(|value| value.parse().ok()) {
                Some(value) => seed = value,
                None => return usage_error("--seed требует число"),
            },
            "--dt-ms" => match args.next().and_then(|value| value.parse::<f32>().ok()) {
                Some(value) if value > 0.0 => dt_ms = value,
                _ => return usage_error("--dt-ms требует число > 0"),
            },
            other => return usage_error(&format!("неизвестный аргумент «{other}»")),
        }
    }

    let settings = match Settings::load(&settings_path) {
        Ok(Some(settings)) => settings,
        Ok(None) => {
            eprintln!("llm_smoke: нет файла {}", settings_path.display());
            return ExitCode::from(2);
        }
        Err(error) => {
            eprintln!("llm_smoke: {}: {error}", settings_path.display());
            return ExitCode::from(2);
        }
    };

    let Some(providers) = settings.llm.clone() else {
        eprintln!(
            "llm_smoke: в {} нет секции \"llm\" (SlotProviders)",
            settings_path.display()
        );
        return ExitCode::from(2);
    };

    let models = providers.models();
    let Some(model) = model.or_else(|| models.first().cloned()) else {
        eprintln!("llm_smoke: секция \"llm\" не содержит ни одной модели");
        return ExitCode::from(2);
    };

    if !models.iter().any(|known| known == &model) {
        eprintln!(
            "llm_smoke: модель «{model}» не сконфигурирована; доступны: {}",
            models.join(", ")
        );
        return ExitCode::from(2);
    }

    let slot_settings = providers
        .settings_for_model_in_slot(&model, LLM_TEAM)
        .expect("the model was just checked against the document");
    let key = slot_settings.provider.resolve_key();

    if key.is_none() {
        eprintln!(
            "llm_smoke: ключ не найден (api_key_env = {:?}); партия пойдёт в фолбэк builtin. \
             Задайте переменную окружения и повторите.",
            slot_settings.provider.api_key_env
        );
    }

    if slot_settings.requires_tls() && !max_ai_llm::config::tls_available() {
        eprintln!(
            "llm_smoke: base_url — https://, а сборка без фичи tls; соберите пример с \
             --features tls (скрипт game-client/tools/llm-smoke.ps1 делает это сам)."
        );
        return ExitCode::from(2);
    }

    if let Err(error) = std::fs::create_dir_all(&out_dir) {
        eprintln!("llm_smoke: каталог {}: {error}", out_dir.display());
        return ExitCode::from(2);
    }

    let log_path = out_dir.join("llm-smoke.log");
    let mut log = match std::fs::File::create(&log_path) {
        Ok(file) => file,
        Err(error) => {
            eprintln!("llm_smoke: лог {}: {error}", log_path.display());
            return ExitCode::from(2);
        }
    };

    let config = AppConfig::default()
        .with_data_dir(&data_dir)
        .with_assets_dir(&assets_dir)
        .with_mode(AppMode::Demo)
        .with_autosave(false);

    let mut app = App::new(config);

    if let Err(error) = app.init_assets() {
        eprintln!("llm_smoke: данные игры ({}): {error:#}", data_dir.display());
        return ExitCode::FAILURE;
    }

    app.set_slot_providers(Some(providers.clone()));

    let mut setup = LocalSetup::default();
    setup.world = world;
    setup.seed = seed;
    setup.opponent = 1;
    setup.timer = 0;
    setup.endturn = 0;
    setup.play_mode = PlayMode::TurnBased;
    setup.victory_type = VictoryType::Duration;
    setup.victory_limit = turns as i32 + 5;
    setup.team_types = [TeamKind::None; max_app::LOCAL_TEAM_COUNT];
    // RED is the idle human seat: the local match machine requires one human, and
    // the LLM takes the opponent slot the player would normally fight.
    setup.team_types[0] = TeamKind::Player;
    setup.team_types[usize::from(LLM_TEAM.0)] = TeamKind::Computer;
    setup.team_types[usize::from(BUILTIN_TEAM.0)] = TeamKind::Computer;
    setup.set_team_driver(LLM_TEAM, Some(max_app::llm::driver_id_for_model(&model)));

    if let Err(error) = app.start_local_game(&setup) {
        eprintln!("llm_smoke: старт партии: {error}");
        return ExitCode::FAILURE;
    }

    let header = format!(
        "# llm_smoke: {} vs builtin\n# model={model} base_url={} tls={} turns={turns} world={world} seed={seed}\n# key: {}\n",
        slot_settings.provider.model,
        slot_settings.provider.base_url,
        max_ai_llm::config::tls_available(),
        if key.is_some() { "DEEPSEEK_API_KEY (set)" } else { "missing" }
    );
    print!("{header}");
    let _ = log.write_all(header.as_bytes());

    let frame = Duration::from_secs_f32((dt_ms / 1000.0).max(0.001));
    let started = Instant::now();
    let mut rounds = 0u32;
    let mut previous = Tokens::default();

    while rounds < turns {
        if !run_until_player_turn(&mut app, frame) {
            break;
        }

        if app.local().is_none_or(|local| local.finished()) {
            break;
        }

        app.local_end_turn_forced();
        rounds += 1;

        let reached = run_until_player_turn(&mut app, frame);
        let report = app.driver_report(LLM_TEAM);
        let tokens = Tokens::from_report(report.as_ref());
        let delta = tokens.delta(&previous);
        previous = tokens;

        let text = round_text(rounds, report.as_ref(), &delta);
        print!("{text}");
        let _ = log.write_all(text.as_bytes());
        let _ = log.flush();

        if !reached {
            let _ = writeln!(log, "# партия завершилась на ходе {rounds}");
            break;
        }
    }

    let summary = format!(
        "LLM SMOKE: rounds={rounds}/{turns} wall={:.1}s final_turn={} {} \n",
        started.elapsed().as_secs_f64(),
        app.state_ref().turn_counter(),
        if rounds > 0 { "PASS" } else { "FAIL" }
    );
    print!("{summary}");
    let _ = log.write_all(summary.as_bytes());
    let _ = log.flush();

    println!("llm_smoke: лог {}", log_path.display());

    if rounds > 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Token accounting of one report (the driver keeps cumulative counters).
#[derive(Debug, Clone, Copy, Default)]
struct Tokens {
    input: u64,
    output: u64,
    calls: u32,
    commands: u32,
}

impl Tokens {
    fn from_report(report: Option<&DriverReport>) -> Self {
        match report {
            Some(report) => Self {
                input: report.input_tokens,
                output: report.output_tokens,
                calls: report.calls,
                commands: report.commands,
            },
            None => Self::default(),
        }
    }

    fn delta(&self, previous: &Self) -> Self {
        Self {
            input: self.input.saturating_sub(previous.input),
            output: self.output.saturating_sub(previous.output),
            calls: self.calls.saturating_sub(previous.calls),
            commands: self.commands.saturating_sub(previous.commands),
        }
    }
}

/// One round's log block: tokens, cost, commands and the prompt the model saw.
fn round_text(round: u32, report: Option<&DriverReport>, delta: &Tokens) -> String {
    let mut text = String::new();
    let cost = delta.input as f64 / 1_000_000.0 * price("LLM_PRICE_INPUT_PER_M", 0.27)
        + delta.output as f64 / 1_000_000.0 * price("LLM_PRICE_OUTPUT_PER_M", 1.10);

    let failed = report.map_or(0, |report| report.failed_calls);

    text.push_str(&format!(
        "\n=== round {round} ===\nmodel={} calls={} failed_calls={} commands={} input_tokens={} output_tokens={} estimated_cost_usd={cost:.6}\n",
        report.map(|report| report.model.as_str()).unwrap_or("<no driver>"),
        delta.calls,
        failed,
        delta.commands,
        delta.input,
        delta.output,
    ));

    if delta.calls > 0 && delta.input == 0 {
        text.push_str(
            "# the provider reported no usage: likely a refusal; the host falls back to \
             BuiltinForTurn (§4.5)\n",
        );
    }

    if let Some(report) = report {
        if report.rejected > 0 {
            text.push_str(&format!("rejected_calls={}\n", report.rejected));
        }

        // The model's reasoning trace: diagnostics, never a command (owner decision
        // 2026-12-02). It is present only when the slot sets `show_reasoning`.
        if let Some(reasoning) = &report.reasoning {
            text.push_str("--- AI thinking (reasoning_content) ---\n");
            text.push_str(reasoning);
            if !reasoning.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(&format!(
                "--- end AI thinking ({} reasoning tokens) ---\n",
                report.reasoning_tokens
            ));
        }

        text.push_str("--- commands ---\n");
        if report.recent_commands.is_empty() {
            text.push_str("<none>\n");
        } else {
            for command in &report.recent_commands {
                text.push_str(command);
                text.push('\n');
            }
        }

        text.push_str(&format!(
            "--- prompt (estimated {} tokens) ---\n",
            report.last_prompt_tokens
        ));
        match &report.last_prompt {
            Some(prompt) => {
                text.push_str(prompt);
                if !prompt.ends_with('\n') {
                    text.push('\n');
                }
            }
            None => text.push_str("<none>\n"),
        }
        text.push_str("--- end prompt ---\n");
    }

    text
}

/// `env` override of a price, USD per 1M tokens.
fn price(variable: &str, default: f64) -> f64 {
    std::env::var(variable)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

/// Runs frames until the human team's turn is in progress; `false` — the match ended.
fn run_until_player_turn(app: &mut App, frame: Duration) -> bool {
    for _ in 0..FRAME_LIMIT {
        if app.local().map(|local| local.phase) == Some(LocalPhase::PlayerTurn) {
            return true;
        }

        if app.local().is_none_or(|local| local.finished()) {
            return false;
        }

        app.local_update(frame.as_secs_f32());
        // The interactive frame pace: the driver deadline is counted in polls.
        std::thread::sleep(frame);
    }

    app.local().map(|local| local.phase) == Some(LocalPhase::PlayerTurn)
}

fn usage_error(message: &str) -> ExitCode {
    eprintln!("llm_smoke: {message}\n\n{USAGE}");
    ExitCode::from(2)
}
