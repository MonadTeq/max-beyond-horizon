//! Small parsers, logging and the help text of the launcher.
//!
//! Split from `main` under HR-2.2; behaviour-neutral.

use std::path::Path;

use super::*;

/// Log level from `MAX_LOG`/`RUST_LOG`.
///
/// `tracing-subscriber` is built without `env-filter`, so `RUST_LOG` by
/// itself does not work. For smoke logs (passing 52/54/45 and the relay)
/// we accept a simple level (`debug`, `trace`, …); `target=level` is also
/// accepted, but the target is ignored — the level is applied globally.
pub(crate) fn log_level() -> tracing_subscriber::filter::LevelFilter {
    for name in ["MAX_LOG", "RUST_LOG"] {
        let Ok(value) = std::env::var(name) else {
            continue;
        };
        let value = value.trim();
        if let Ok(level) = value.parse() {
            return level;
        }
        if let Some((_, level)) = value.rsplit_once('=') {
            if let Ok(level) = level.trim().parse() {
                return level;
            }
        }
    }
    tracing_subscriber::filter::LevelFilter::INFO
}

/// `MAXBRH_TRACY=1|true|yes|on` — the environment form of `--tracy`.
///
/// Same truthiness as `MAX_TICK_PROFILE` (`max_app::profile`): a value the user
/// did not mean as "on" (`0`, an empty string) keeps the client off.
pub(crate) fn tracy_env_enabled() -> bool {
    std::env::var("MAXBRH_TRACY")
        .map(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
        .unwrap_or(false)
}

/// `MAXBRH_DEBUG_TRACE=1|true|yes|on` — the environment form of `--debug-trace`.
///
/// Same truthiness as [`tracy_env_enabled`]: a value the user did not mean as
/// "on" (`0`, an empty string) keeps the telemetry pipeline off.
pub(crate) fn debug_trace_env_enabled() -> bool {
    std::env::var("MAXBRH_DEBUG_TRACE")
        .map(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
        .unwrap_or(false)
}

/// One SDL window input → the UI [`InputEvent`].
///
/// Left button — select/attack, right — move order/cancel (M4.3).
#[cfg(feature = "sdl")]
pub(crate) fn input_event(input: WindowInput) -> InputEvent {
    match input {
        WindowInput::Key(WindowKey::Escape) => InputEvent::Key(Key::Escape),
        WindowInput::Key(WindowKey::Enter) => InputEvent::Key(Key::Enter),
        WindowInput::Key(WindowKey::Tab) => InputEvent::Key(Key::Tab),
        WindowInput::Key(WindowKey::Backspace) => InputEvent::Key(Key::Backspace),
        WindowInput::Key(WindowKey::Up) => InputEvent::Key(Key::Up),
        WindowInput::Key(WindowKey::Down) => InputEvent::Key(Key::Down),
        WindowInput::Key(WindowKey::Left) => InputEvent::Key(Key::Left),
        WindowInput::Key(WindowKey::Right) => InputEvent::Key(Key::Right),
        WindowInput::Key(WindowKey::PageUp) => InputEvent::Key(Key::PageUp),
        WindowInput::Key(WindowKey::PageDown) => InputEvent::Key(Key::PageDown),
        WindowInput::Key(WindowKey::F1) => InputEvent::Key(Key::F1),
        WindowInput::Key(WindowKey::Char(character)) => InputEvent::Key(Key::Char(character)),
        WindowInput::Key(WindowKey::Alt(character)) => InputEvent::Key(Key::Alt(character)),
        WindowInput::Key(WindowKey::Other) => InputEvent::Key(Key::Other),
        WindowInput::MouseMove { x, y } => InputEvent::MouseMove(x, y),
        WindowInput::MouseDoubleClick { x, y } => InputEvent::MouseDoubleClick(x, y),
        WindowInput::MouseClick { x, y } => InputEvent::MouseClick(x, y),
        WindowInput::MouseRelease { x, y } => InputEvent::MouseRelease(x, y),
        WindowInput::MouseRightClick { x, y } => InputEvent::RightClick(x, y),
        WindowInput::MouseWheel { notches } => InputEvent::MouseWheel(notches),
    }
}

/// `--scale`: `None`/`0` — fit to the desktop, otherwise 1..=8.
#[cfg(feature = "sdl")]
pub(crate) fn normalized_window_scale(scale: Option<u32>) -> Option<u32> {
    match scale {
        None | Some(0) => None,
        Some(value) => Some(value.clamp(1, max_render::frame_scale::MAX_SCALE)),
    }
}

pub(crate) fn parse_endpoint(value: &str) -> Result<(String, u16)> {
    match value.rsplit_once(':') {
        Some((host, port)) if !host.is_empty() => {
            let port: u16 = port
                .parse()
                .with_context(|| format!("некорректный порт в {value}"))?;
            Ok((host.to_string(), port))
        }
        _ => Ok((value.to_string(), DEFAULT_GRPC_PORT)),
    }
}

/// `--connect <host[:port]>` without `--join`: the direct P2P host endpoint.
///
/// The fallback port is the host's ENet port ([`DEFAULT_HOST_PORT`] = 31554),
/// not the Horizon gRPC port: no Horizon RPC is involved in the host mode.
pub(crate) fn parse_direct_endpoint(value: &str) -> Result<(String, u16)> {
    match value.rsplit_once(':') {
        Some((host, port)) if !host.is_empty() => {
            let port: u16 = port
                .parse()
                .with_context(|| format!("некорректный порт в {value}"))?;
            Ok((host.to_string(), port))
        }
        _ => Ok((value.to_string(), DEFAULT_HOST_PORT)),
    }
}

pub(crate) fn parse_u32(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<u32> {
    let value = args
        .next()
        .with_context(|| format!("{flag} требует число"))?;
    value
        .parse()
        .with_context(|| format!("{flag}: ожидалось число, получено {value}"))
}

pub(crate) fn parse_u8(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<u8> {
    let value = args
        .next()
        .with_context(|| format!("{flag} требует число"))?;
    value
        .parse()
        .with_context(|| format!("{flag}: ожидалось число 0..=255, получено {value}"))
}

pub(crate) fn parse_level(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<u8> {
    let value = parse_u8(args, flag)?;

    if ResourceLevel::new(value).is_none() {
        bail!("{flag}: уровень ресурсов должен быть 0..=2, получено {value}");
    }

    Ok(value)
}

/// Repository root, if `cargo run` is launched from `game-client/` or the root.
pub(crate) fn repository_root() -> Option<PathBuf> {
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

/// Directory of the per-turn UAT autosaves (`--uat`/`--autosave-every-turn`).
///
/// Precedence: `--uat-save-dir`, `<user_dir>/qa-uat/saves` of the player-data
/// root, the catalog root of a portable installation, the repository root of a
/// development checkout, the working directory. The data directory with `MAX.RES`
/// is deliberately not a candidate: in a checkout it is the read-only Interplay
/// Oracle (HR-3.1).
pub(crate) fn resolve_uat_saves_dir(
    explicit: Option<&Path>,
    user_dir: Option<&Path>,
    game_root: Option<&Path>,
    repository_root: Option<&Path>,
) -> PathBuf {
    let uat_dir = |root: &Path| {
        root.join(max_app::saveload::UAT_DIR)
            .join(max_app::saveload::UAT_SAVES_DIR)
    };

    explicit
        .map(Path::to_path_buf)
        .or_else(|| user_dir.map(uat_dir))
        .or_else(|| game_root.map(uat_dir))
        .or_else(|| repository_root.map(uat_dir))
        .unwrap_or_else(|| {
            PathBuf::from(max_app::saveload::UAT_DIR).join(max_app::saveload::UAT_SAVES_DIR)
        })
}

pub(crate) fn print_help() {
    println!(
        "\
maxgame — клиент M.A.X. (core + net + assets + render)

ИСПОЛЬЗОВАНИЕ:
    maxgame.exe [ОПЦИИ]                     # по умолчанию — GUI (окно SDL3)
    maxgame.exe --demo <save> [--turns N] [ОПЦИИ]
    maxgame.exe --new-game [ОПЦИИ]
    maxgame.exe --host [--listen <ip>] [--host-port <port>] [--min-players N] [--host-policy pause|eliminate] [--turns N] [ОПЦИИ]
    maxgame.exe --connect <host:port>                   # прямой гость P2P-хоста (режим хоста)
    maxgame.exe --connect <host[:port]> --join <game_id> [--sdl] [ОПЦИИ]

РЕЖИМЫ:
    (без флагов)         интерактивное меню: создать/выбрать игру и играть
                         (GUI по умолчанию, feature sdl в default-features;
                         то же, что --ui)
    --ui                 совместимый alias для запуска по умолчанию (GUI)
    --demo <save>        V70-сейв → N тиков → digest (headless)
    --new-game           локальная партия (setup::generate_map) + кадр
    --host               сервер P2P-режима: ENet + лобби 28…34 и свой
                         игровой цикл за команду хоста (headless)
    --listen <ip>        адрес ENet-сервера хоста (по умолчанию 0.0.0.0)
    --host-port <port>   UDP-порт ENet-сервера хоста (31554)
    --min-players N      READY-порог лобби, включая хоста (2; 1..=4)
    --host-policy P      политика сессии: pause (по умолчанию) | eliminate
    --connect <host>     Horizon gRPC (порт по умолчанию {}) + ENet-сессия;
                         без --join — прямой адрес ENet-сервера хоста
    --join <game_id>     игра для --connect (режим Horizon)
    --sdl                окно SDL3 для --connect --join (feature sdl — в default)
    --record <file.qa>   записать ручную игру в QA-сценарий (GUI; --ui не нужен;
                         существующий файл не перезаписывается — суффикс -1;
                         без SDL запись доступна как API max_app::qa::Recorder)

НАСТРОЙКИ ГРАФИКИ (диалог Setup главного меню, кнопка Setup):
    Resolution → циклическая кнопка по 9 стандартным разрешениям окна
                         (640x480, 800x600, 1024x768, 1280x960, 1280x720,
                         1366x768, 1600x900, 1920x1080, 1920x1440; клик/Space/
                         Left-Right): окно открывается точно WxH, кадр
                         640x480·S вписывается дробно, у 16:9 — поля
                         (letterbox). Смена на лету (презентация only: состояние
                         партии, симуляция и сессия не меняются); широкая рамка
                         пересчитывается под новое разрешение
    Filter → nearest / linear
                         фильтр финального блита кадра в swapchain (сам кадр 1:1
                         не меняется): nearest — по умолчанию, linear — сглаженный
                         блит. Клик/Space/Left-Right
    GPU adapter → Auto / <имена Vulkan-адаптеров>
                         адаптер, на котором создаётся устройство AA-пути
                         (SDL 3.5 даёт выбор класса high-performance/low-power;
                         имя сопоставляется с классом). Выбор пересоздаёт
                         устройство на следующем кадре и ПЕРЕЗАПИСЫВАЕТ
                         display.gpu_adapter в settings.jsonc (комментарии файла
                         сохраняются), поэтому переживает перезапуск
    Приоритет на запуске — CLI > settings.jsonc > дефолт; Resolution/Filter
    действуют до выхода (файл не перезаписывают), GPU adapter — сохраняется.
    Выход из игры — Esc/главное меню (пункта Exit в окне больше нет).

ИГРА:
    --turns N            тиков в --demo (5); с --uat/--autosave-every-turn --
                         число ходов, которые демо играет (см. UAT/ДЕБАГ);
                         в --connect и --host -- лимит ходов (0 — без лимита)
    --reconnect-attempts N   попыток переподключения при разрыве ENet (3; 0 — выкл.)
    --reconnect-timeout S    таймаут одной попытки переподключения в секундах (10)
    --join-retry-attempts N  попыток первого подключения после Create game (6;
                             0 — одна попытка без ретраев)
    --join-retry-timeout S   таймаут одной попытки подключения в секундах (4);
                             backoff 1,2,3,5,8,11 с, окно ретраев ~30 с
    --turn-wait N        окно ввода в фазе PLAY сессии, секунды (0 — сразу)
    --scale N            устаревший путь окна: кадр 640x480 × N (pixel-perfect,
                         S=1; 0 — подобрать окно под рабочий стол при текущем S).
                         HD с множителем окна — --hd/--hd-scale вместе с --scale
    --fullscreen         окно в безрамочном полноэкранном режиме на весь монитор
                         (Alt+Enter переключает в игре; рендер тот же кадр)
    --hd                 HD-режим ремастера (`remaster-hd.md` §R7): кадр 640x480·S,
                         тайлы/спрайты/хром/шрифты из HD-слоёв (по умолчанию S=2);
                         HD — явный выбор: без флагов игра стартует 1:1 (S=1);
                         презентация only — симуляция, snapshot/CRC и golden 1:1
                         не меняются, без ассетов — по-ассетный fallback
    --hd-scale N         кратность HD: 2 или 4 (включает --hd; 1 — pixel-perfect)
    (без флагов)         S=1 (1:1): кадр 640x480 вписывается в контент-область
                         окна дробно; HD (S=2/4) — только явно (--hd/--hd-scale/
                         --resolution/display.scale). Авто-режим больше не
                         поднимает S до 2 и не до 4 (~15 fps). Пересчёт на
                         ресайзе окна и входе/выходе из полного экрана
                         (Alt+Enter), HD-слои перезагружаются на лету.
                         --resolution/--hd/--hd-scale/--scale N/display.scale/
                         display.resolution/window.scale и выбор в Setup
                         отключают адаптив (до нового запуска без них)
    --resolution WxH     стандартное целевое разрешение ОКНА (9 значений:
                         640x480, 800x600, 1024x768, 1280x960, 1280x720,
                         1366x768, 1600x900, 1920x1080, 1920x1440; скрытый
                         legacy-alias 2560x1920): окно открывается точно WxH,
                         S выводится из цели (наибольший S с fit>=1), кадр
                         вписывается дробно; у 16:9 — чёрные поля по бокам
                         (letterbox). Не сочетается с --scale; с --hd-scale —
                         только при совпадении S. Презентация only
    --aa off|fxaa|smaa   GPU-сглаживание кадра (Vulkan/SPIR-V, затем blit):
                         off — без сглаживания (дефолт), fxaa — один проход,
                         smaa — три прохода (края → веса → смешивание, LUT
                         AreaTex/SearchTex); только GUI и только при S>1;
                         snapshot/CRC и golden 1:1 не меняются
    --filter nearest|linear
                         фильтр финального блита кадра в swapchain
                         (widescreen-and-filter-design.md §F2): nearest —
                         дефолт (pixel-perfect 1:1 байт-в-байт), linear —
                         опциональный билинейный блит при k>=1 (k<1 всегда
                         linear); кадр, snapshot/CRC и golden не меняются
    --widescreen [on|off|auto]
                         широкоэкранная карта W1 (aspect-fit): логический кадр
                         (W,480), окно карты (180,18)..(W-13,H-15), панели по
                         краям 1:1 без растяжения; по умолчанию выкл (640x480).
                         auto — вкл при цели шире 4:3
    --bloom off|on       мягкое свечение (bloom-design.md): маски эмиссива из
                         кадра до AA (огни+бирюза заводов, вспышки взрывов/
                         выстрелов, зелёная полоска топлива), сепарабельный
                         blur ¼-разрешения, аддитивный композит после AA;
                         7 проходов GPU. Только GUI и только при S>1;
                         дефолт on (решение владельца 2026-12-05), при S=1 —
                         принудительно off (golden 1:1 байт-в-байт);
                         snapshot/CRC не меняются
    --bloom-intensity N  сила базового ореола, 0..=100 % (по умолчанию 50)
    --bloom-radius N     размер базового ореола в логических пикселях
                         640x480, 1..=4 (по умолчанию 2; одинаков на S=2 и S=4)
    --bloom-flash-intensity N
                         сила ореола взрывов/выстрелов, 0..=100 % (по
                         умолчанию 80 — интенсивнее базового)
    --bloom-flash-radius N
                         размер ореола взрывов/выстрелов, 1..=4 (по умолчанию
                         3 — больше базового радиуса)
    --bloom-fuel-intensity N
                         сила зелёного ореола полоски топлива, 0..=100 % (по
                         умолчанию 30 — умеренная)
    --remaster-dir DIR   каталог HD-ассетов и remaster-manifest.json
                         (по умолчанию game-client/target/remaster)
    --settings PATH      settings.jsonc с разрешением/сглаживанием/GPU-адаптером/
                         масштабом/полным экраном (приоритет CLI > settings.jsonc >
                         дефолт; по умолчанию settings.jsonc рядом с exe
                         (каталог игры), в dev-раскладке — рабочий каталог
                         или корень репозитория). JSONC: комментарии и
                         висячие запятые разрешены; неизвестный ключ — ошибка
    --fps                печатать статистику кадра (`PRESENT: …`) в stderr
                          раз в 60 кадров: бюджет 16.67 мс, измеренный fps,
                          max_fps и over_200fps — число кадров выше лимита
                          200 fps главного цикла (гейт: 0)
    --debug-text         рисовать отладочный текст порта (строки статуса меню и
                          экранов, `LOCAL · turn … · tick=…`, журнал HUD).
                          По умолчанию выключен — оригинальные экраны его не
                          имеют. То же — MAXBRH_DEBUG_TEXT=1. Презентация only:
                          snapshot/CRC не меняются
    --tracy              запустить Tracy-клиент для этого прогона (сборка с
                          feature profile-tracy; без фичи — сообщение и обычный
                          запуск). То же — MAXBRH_TRACY=1. Наблюдение only:
                          snapshot/CRC не меняются (development/profiling.md)
    --debug-trace        включить телеметрию (спаны DEBUG + 4 метрики каталога;
                          OTLP только в сборке с feature telemetry, без фичи —
                          сообщение и обычный запуск). То же — MAXBRH_DEBUG_TRACE=1.
                          Наблюдение only: логи в logs/maxgame.log (MAXBRH_LOG_FILE),
                          snapshot/CRC не меняются (docs/qa/test-infrastructure-design.md §11)
    --metrics-endpoint N порт OTLP HTTP-экспортёра (7070; MAXBRH_OTLP_ENDPOINT
                          задаёт полный адрес). Действует только с --debug-trace
    --seed N             seed ГПСЧ для --new-game
    --raw/--fuel/--gold/--derelicts N   уровни ресурсов 0..=2 (по умолчанию 1/1/1/0)
    --world N            планета 0..=23 (по умолчанию 0 — Snowcrab)
    --player <name>      имя игрока в лобби
    --team N             слот команды 0..=3
    --clan N             клан 0..=8 (0 — случайный)
    --password <pw>      пароль игры
    --out <frame.ppm>    записать кадр --new-game в PPM

UAT/ДЕБАГ (docs/development/uat-debugging.md):
    --uat                режим UAT: в конце каждого хода писать отдельный
                         save<turn>.dta в <каталог игры>/qa-uat/saves (слот 10
                         не перезаписывается) и панику с backtrace в
                         logs/maxgame.log (RUST_BACKTRACE=full, если не задан).
                         В --demo играет --turns ходов headless и пишет сейв
                         каждого хода
    --autosave-every-turn  только per-turn автосейв (без panic-backtrace)
    --uat-save-dir DIR   каталог per-turn сейвов (по умолчанию
                         <каталог игры>/qa-uat/saves; требует --uat или
                         --autosave-every-turn)

ДАННЫЕ:
    --data-dir <dir>     каталог MAX.RES/COLOR.PAL (по умолчанию origins/max-original)
    --user-dir <dir>     каталог данных игрока: saves/, missions/, preferences.ini
                         и qa-uat/ (alias --save-dir); по умолчанию — каталог
                         установки (корень portable-каталога, иначе текущая
                         рабочая папка). Данные оригинала не используются
    --assets-dir <dir>   каталог PATCHES.RES (по умолчанию assets)
    --world-dir <dir>    каталог .WRL-карт (по умолчанию рядом с MAX.RES)
    --max-res/--patches/--palette <path>   отдельные пути
    --handshake-patches <path>             PATCHES.RES только для data_hash
                                           (необязательно: без флага клиент сам
                                           пробует полный хэш, затем только
                                           MAX.RES — сервер без PATCHES.RES)
    --width/--height N   размер **кадра** (по умолчанию 640x480 — окно
                         оригинала); окно = кадр × --scale

ПРИМЕРЫ:
    maxgame.exe                                     # GUI: меню + партия
    maxgame.exe --demo origins\\max-original\\SAVE1.CAM --turns 5
    maxgame.exe --new-game --world 12 --seed 42 --out frame.ppm
    maxgame.exe --connect 127.0.0.1:8082 --join demo --sdl
    cargo run -p max_app                             # из game-client/: GUI (default)
    cargo run -p max_app --features sound            # GUI + звук
    cargo run -p max_app --no-default-features -- --demo ...   # headless

ОКРУЖЕНИЕ:
    MAX_LOG=debug|trace           уровень логов (RUST_LOG тоже читается;
                                  без env-filter — простой глобальный уровень)
",
        DEFAULT_GRPC_PORT
    );
}
