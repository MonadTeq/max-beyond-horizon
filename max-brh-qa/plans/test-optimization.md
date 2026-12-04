# Аудит времени тестов и план оптимизации

- **Проект:** M.A.X. : Beyond Rust Horizon (BRH)
- **Дата:** 2026-12-04
- **Роль:** QA
- **Область:** workspace `max-brh` (8 крейтов, 211 тестовых бинарников), внешние
  проекты `max-brh-server`, `max-brh-qa-tools/art-bank`, `max-brh-qa-tools/remaster-encode`.
- **Статус:** только чтение; код, тесты и оракулы не изменялись, коммит не
  выполнялся. Побочный эффект замеров: прогоны отчётов обновили gitignored-файлы
  `max-brh-qa/out/scripted-ai-cycle*/report.md` (те же тесты, те же данные).
- **Правила приёмки:** `max-brh-docs/development/test-organization.md` (Q1–Q6,
  Ar3, D3, D6); политика soak — `max-brh-docs/development/release-checklist.md`
  §2.9; слои QA — `max-brh-qa/plans/qa-plan.md`.
- **Связанный аудит качества:** `max-brh-qa/plans/test-quality-audit.md`
  (2026-11-25: дубликаты, silent skip). Этот документ — про **время**, а не про
  качество утверждений.

---

## 1. Резюме

### 1.1. Цифры

| Набор | Тестов | Время (эта машина, debug) |
|---|---:|---|
| `max-brh`, «быстрый» (всё, кроме `soak` и `bt_training`) | 3281 (+6 skip) | **644.8 с** последовательно (1 поток); 33 % времени — 20 тестов |
| `max_drivers::bt_training` | 39 | ≈**580 с** последовательно; **298.6 с** при 16 потоках |
| `max_app::soak` | 2 | один тест шёл **> 49 мин** и был остановлен |
| Полный набор `max-brh` (с данными) | 3322 | ≈**55 мин** на 16 потоках (доминирует soak) |
| GitHub CI (без лицензионных данных, soak skip) | ≈2900 | 3 конфигурации × набор → **30–60 мин** + сборка |
| CI на машине с данными | 3322 | 3 конфигурации × ≈55 мин → **≈2.5–3 ч** |

Доля тяжёлых: 41 тест (1.2 % набора) даёт ≈**85 %** суммарного времени
(≈3510 с из ≈4150 с).

### 1.2. Ответ владельцу (коротко)

**Да, такое количество тестов нужно — но не в дефолтном CI.** 3281 быстрый тест
и 39 AI-тестов как покрытие оправданы. Проблема не в количестве, а в том, что
**полные матрицы-эксперименты** (bt_training циклы 3–6, soak) стоят в одном
наборе с регрессионными гейтами и гоняются в **трёх** конфигурациях CI:

1. `soak` — один тест > 49 мин, это дефект (ход ИИ не закрывается), а не объём;
2. `bt_training` — 10 мин последовательно, 5 мин на 16 потоках, при этом 39 тестов
   запускаются nextest-ом одновременно и каждый внутри поднимает до 4 потоков —
   на 2-поточном runner это множитель, а не параллелизм;
3. те же матрицы повторяются в `--features sound` и `--no-default-features`, хотя
   звук/headless не меняют семантику AI/симуляции.

Решение: тяжёлые матрицы и soak — в nightly (и релизный гейт), быстрый набор —
в PR-CI; дубликаты слить (пары «отчёт ↔ детерминизм» — это один прогон);
сохранить в CI смоук-представителей матриц, чтобы регрессия пути сетки ловилась
за секунды.

---

## 2. Инвентаризация

### 2.1. `max-brh` (основной workspace)

| Крейт | Тестов (nextest) | Основные бинарники |
|---|---:|---|
| `max_app` | 1382 (696 lib + 686 интеграционных) | `app`, `qa_driver`, `hd_presentation`, `turn_based`, `local_sp`, `save_load`, `soak` |
| `max_core` | 1089 (577 lib + 512 интеграционных) | `production`, `phase5_ai_determinism`, `ai_build_chain`, `phase4_*` |
| `max_render` | 339 (278 lib + 61 интеграционный) | `hd_sprites`, `hd_chrome`, `hd_terrain`, `render_pure` |
| `max_net` | 107 lib | wire/lobby/state |
| `max_ai_llm` | 117 (98 lib + 19 интеграционных) | `chat`, `llm_fallback`, `replay_without_llm` |
| `max_assets` | 137 (97 lib + 40 интеграционных) | `asset_inventory`, `remaster`, `flic_assets` |
| `max_drivers` | 119 (33 lib + 86 интеграционных) | `bt_training` (39), `ai_vs_ai` (6), `driver_host` |
| `max_types` | 32 lib | enums/geo/map |
| **Итого** | **3322** (211 бинарников) | |

`#[ignore]` с данными: 6 тестов (3 MVE + 3 FLC) — честные внешние данные.
На чистом checkout без `max-original/` гейты данных дают ≈415 skip (JUnit
2026-11-28) — это ожидаемое поведение, не дефект.

### 2.2. Внешние проекты (свои workspace)

| Проект | Тестов | Где в CI |
|---|---:|---|
| `max-brh-server` | 371 | `ci.sh` стадия 2/4 |
| `art-bank` | 129 unit + 6 интеграционных | нигде (ручной/nightly) |
| `remaster-encode` | 26 | нигде (ручной/nightly) |

### 2.3. Конфигурации nextest

`.config/nextest.toml`: `default` — retries 1, `ci` — retries 2 + JUnit
(`report-skipped = "ignored"`), 4 P2P-гейта получают retries 3. Профиля
«nightly»/фильтра тяжёлых тестов **нет**.

---

## 3. Методика измерений

- Инвентаризация: `cargo nextest list --workspace` (3322 теста, 211 бинарников).
- **Изолированные времена**: `cargo nextest run --workspace -E 'not binary(soak)
  and not binary(bt_training)' --test-threads 1 --retries 0 --profile ci` —
  JUnit с временем каждого теста, 644.8 с, 0 падений (6 skip).
- **bt_training**: каждый тяжёлый тест отдельно (`--test-threads 1`), затем
  весь бинарник с настройками CI (`--test-threads` = ядра), чтобы измерить
  эффект параллелизма.
- **soak**: отдельный прогон; тест не завершился за 49 мин — остановлен.
- **Внешние проекты**: `cargo test --release` для art-bank, `cargo nextest run
  --workspace` для сервера.
- **Оговорки:** debug-профиль (как в CI); i9-9900K 8C/16T, 128 ГБ, warm build;
  retries выключены, чтобы видеть чистые времена; на 2-поточном GitHub-runner
  времена выше; soak зависит от наличия `max-original/`.

Команды воспроизведения — приложение A; сырые данные — приложение B.

---

## 4. Измерения

### 4.1. Быстрый набор: где время

Изолированные суммы по бинарникам (3281 тест, 644.4 с):

| Бинарник | Тестов | Сумма, с |
|---|---:|---:|
| `max_app::qa_driver` | 15 | 64.1 |
| `max_app::hd_presentation` | 15 | 53.2 |
| `max_app` (lib) | 696 | 49.2 |
| `max_app::turn_based` | 6 | 26.9 |
| `max_app::presentation_gate` | 11 | 23.6 |
| `max_app::mission_ai` | 3 | 21.3 |
| `max_assets::asset_inventory` | 4 | 21.0 |
| `max_drivers::ai_vs_ai` | 6 | 21.0 |
| `max_core` (lib) | 577 | 19.6 |
| `max_app::local_sp` | 15 | 15.0 |
| `max_app::app` | 21 | 14.7 |
| `max_app::save_load` | 13 | 12.6 |
| `max_app::channel_equivalence` | 9 | 11.7 |
| `max_render::hd_sprites` | 16 | 9.0 |
| … | … | … |

Хвост из 20 самых долгих тестов быстрого набора — 210 с (33 %); остальные 3261
тест — 434 с. То есть «быстрый» набор тоже вырос: `qa_driver` гоняет полные
`.qa`-сценарии, `hd_presentation` рендерит кадры 640×480, `turn_based` и
`ai_vs_ai` прогоняют живые машины ходов.

### 4.2. Топ-20 по длительности (все измеренные)

Время — изолированное (1 поток), чтобы тесты не мешали друг другу; в скобках —
время при 16 потоках, где оно измерено.

| # | Тест | Файл | Время |
|---:|---|---|---:|
| 1 | `soak::short_headless_soak_completes_and_is_deterministic` | `max_app/tests/soak.rs:41` | **> 2940 с** (остановлен) |
| 2 | `bt_training::cycle4_report` | `max_drivers/tests/bt_training.rs:6086` | 232.8 с (298.6) |
| 3 | `bt_training::cycle5_report` | `bt_training.rs:7418` | 123.1 с (192.2) |
| 4 | `bt_training::cycle4_seed_determinism` | `bt_training.rs:6041` | 54.0 с (115.3) |
| 5 | `bt_training::cycle6_long_soak_report` | `bt_training.rs:8180` | 44.6 с (98.3) |
| 6 | `qa_driver::research_help_script_passes_through_the_real_input_path` | `max_app/tests/qa_driver.rs:425` | 27.3 с |
| 7 | `bt_training::strategy_matrix_vs_builtin` | `bt_training.rs:2478` | 22.8 с (49.5) |
| 8 | `bt_training::cycle6_long_soak_determinism` | `bt_training.rs:8164` | 21.9 с (57.0) |
| 9 | `asset_inventory::real_distribution_manifest_matches_the_stage_one_gate` | `max_assets/tests/asset_inventory.rs` | 20.9 с |
| 10 | `turn_based::the_live_loop_visits_every_slot_in_oracle_order_for_eight_rounds` | `max_app/tests/turn_based.rs` | 17.4 с |
| 11 | `bt_training::cycle3_scenario_matrix` | `bt_training.rs:4651` | 16.6 с (49.9) |
| 12 | `mission_ai::mission_load_ai_produces_units_after_load` | `max_app/tests/mission_ai.rs:307` | 16.0 с |
| 13 | `net::p2p::tests::gate_h5_guest_standalone_reconnect_resumes_with_resume54` | `max_app/src/net/p2p_tests.rs` | 10.9 с |
| 14 | `presentation_gate::snapshot_bytes_and_digest_do_not_depend_on_the_presentation_profile` | `max_app/tests/presentation_gate.rs:199` | 10.5 с |
| 15 | `qa_driver::sp_full_script_passes_through_the_real_input_path` | `qa_driver.rs:172` | 8.9 с |
| 16 | `channel_equivalence::apply_now_and_submit_tick_are_equivalent_for_every_ui_command` | `max_app/tests/channel_equivalence.rs` | 8.6 с |
| 17 | `ai_vs_ai::gate5_command_order_is_keyed_not_wall_clock` | `max_drivers/tests/ai_vs_ai.rs` | 8.6 с |
| 18 | `net::p2p::tests::gate_v_killed_host_successor_plays_to_ten_turns` | `p2p_tests.rs` | 8.0 с |
| 19 | `hd_presentation::the_hd_terrain_follows_the_mission_map` | `max_app/tests/hd_presentation.rs` | 8.0 с |
| 20 | `hd_presentation::the_hd_terrain_follows_a_planet_switch` | `hd_presentation.rs` | 7.9 с |

`max_app::soak` — не «медленный тест», а **зависание**: штатный `soak_headless`
на 120 ходов в debug занимает 21.8 с (`release-checklist.md` §2.9), а тест на
6 ходов не уложился в 49 мин. Это отдельный дефект (см. 4.4).

### 4.3. `bt_training`: сетки и их стоимость

39 тестов, но 9 из них — не проверки свойства, а **прогоны сеток** с отчётом
(`max-brh-qa/out/scripted-ai-cycle*/report.md`); ещё 10 — матчи-сценарии. Число
матчей на тест:

| Тест | Сетка | Матчей | Время |
|---|---|---:|---:|
| `cycle4_report` | 24 сценария × 3 сида × 2 режима (Full/FoW) + 3 стратегии × 10 сидов + фиксы | ≈184 | 232.8 с |
| `cycle5_report` | турнир 10 сидов × 3 профиля × 60 раундов + полировка 3 сида × 7 | ≈51 | 123.1 с |
| `cycle4_seed_determinism` | 2 сценария × 10 сидов × 2 повтора | 40 | 54.0 с |
| `cycle6_long_soak_report` | 3 сида × (after/before) × 120 раундов | 6 | 44.6 с |
| `strategy_matrix_vs_builtin` | 10 стратегий против builtin | ≈10+ | 22.8 с |
| `cycle6_long_soak_determinism` | 1 сид × 2 повтора × 120 раундов | 2 | 21.9 с |
| `cycle3_scenario_matrix` | 24 ячейки (сценарий × стратегия) × 3 сида + 23 фикса × 3 | ≈141 | 16.6 с |
| `cycle5_tournament_determinism` | 2 сида × 2 повтора × 60 раундов | 4 | 8.0 с |
| `baseline_vs_builtin` | 14 раундов | 1 | 2.6 с |
| остальные 30 (фокусные) | 1–2 матча | — | < 1 с каждый |

Итого ≈580 с последовательно; при запуске всего бинарника nextest-ом (39 тестов
одновременно, каждый до 4 внутренних потоков) — 298.6 с на 16 потоках и
1024.8 с суммы времён: **переподписка потоков съедает выигрыш**, а на 2-поточном
runner превращается в множитель.

### 4.4. `soak`: разбор зависания

- Тест `short_headless_soak_completes_and_is_deterministic` (`tests/soak.rs:41`):
  2 одинаковых прогона по 6 ходов, `human_ticks = 5`, 2 ИИ, `world = 0`,
  `seed = 0`, `TurnBased`.
- Наблюдение: 49 мин реального времени, ≈2940 с CPU (полное ядро), процесс жив;
  остановлен вручную.
- Предохранитель `run_soak` — `frame_limit_per_turn × turns` = 50 000 × 6 =
  300 000 кадров (`soak.rs:363`). При наблюдаемом темпе (≈10 мс/кадр в этой
  сцене) это ≈50 мин — то есть тест идёт **на границе предохранителя**, а не
  «медленно считает».
- Тот же debug-бинарник, `soak_headless --turns 120`: 362 502 кадра за 21.8 с
  (`release-checklist.md` §2.9). Шесть ходов идут >49 мин против 21.8 с на 120
  ходов — при в 20 раз меньшем числе ходов это в ≈135 раз дольше; значит, дело
  не в объёме работы, а в зацикленном ходе builtin ИИ в данной сцене (владелец
  уже зафиксировал «дефект закрытия хода builtin»).
- Следствие: тест нельзя держать в дефолтном CI, пока дефект не закрыт; и он не
  даёт полезного сигнала — падает/висит по таймеру, а не по свойству.

### 4.5. Модель CI

Сейчас (`.github/workflows/ci.yml`, `max-brh-cicd/ci.sh`):

- 3 прогона тестов: default, `--features sound`, `--no-default-features`;
- `cargo test --doc` после каждого;
- QA-слой (`.qa` + golden) и soak — отдельные стадии `ci.sh` (Docker).

Стоимость:

| Сценарий | Оценка |
|---|---|
| GitHub, без данных (soak skip, ≈415 skip) | быстрый 644 с + bt ≈580 с CPU на конфигурацию; на 2 vCPU ≥ 612 с + хвост/переподписка → **15–20 мин × 3 = 45–60 мин** + сборка |
| Машина с данными | + soak ≈50 мин на конфигурацию → **≈55 мин × 3 ≈ 2.5–3 ч** |
| QA/golden/soak стадии `ci.sh` | отдельно; P8 (2026-11-16) — 566 с на старом наборе |

Три конфигурации не дают нового покрытия для AI/симуляции: `sound` и headless
меняют только аудио/точку входа. Это чистое умножение времени.

Контрольный замер полного набора **без soak** (3320 тестов, 16 потоков):
**356.8 с** стены при сумме времён 2382 с (конкуренция раздувает каждый тест,
поэтому сумма не равна стене). С soak полный набор ≈ 356.8 + ≈2940 с ≈
**55 мин**. Один этот факт объясняет «часами»: soak не параллелится, а
конфигураций три.

На этом же прогоне при `--retries 0` упал
`net::p2p::tests::gate_g_split_brain...` (`p2p_tests.rs:985`, «guest 11
resumed: left 5, right 6») — гонка под нагрузкой; в CI его спасают retries 3,
но это подтверждает категорию (d).

### 4.6. Внешние проекты

| Проект | Что измерено | Время |
|---|---|---:|
| `max-brh-server` | 371 тест (весь workspace) | 3.2 с тестов; 136.6 с с холодной сборкой |
| `art-bank`, unit | 129 тест | 5.6 с (release) |
| `art-bank`, `full_bank` | 1 тест: 1530 кадров × 2 масштаба через загрузчики клиента | 19.0 с (release) |
| `art-bank`, `reproduce` | ×4-банк из замороженных исходников | на этом checkout **skip** (нет `max-brh-assets/hd/sources_x4`); по замеру владельца ≈700 с |

`art-bank` не входит ни в один CI-конвейер — эти 700 с никого не блокируют, но
и не защищают: их место — nightly/релизный гейт.

---

## 5. Классификация

### 5.1. (a) CI-fast — ядро PR-CI (после P2)

| Группа | Тестов | Время | Почему гейт |
|---|---:|---:|---|
| Unit-тесты всех крейтов | ≈1920 | ≈87 с | приватные инварианты, CRC/форматы |
| Интеграционные сценарии `max_app` (`qa_driver`, `hd_presentation`, `turn_based`, `app`, `save_load`, …) | ≈684 | ≈452 с | публичный контракт и путь игрока |
| Интеграционные core/render/net/assets/drivers | ≈682 | ≈106 с | свойства через публичный API |

Внутри строк: 4 P2P-гейта — 34 с (unit `max_app`), 30 фокусных AI-тестов —
≈18 с (`max_drivers`).

Из 452 с `max_app`-сценариев P2 переносит в nightly ≈ 50 с `qa_driver` и ≈ 35 с
`hd_presentation`; цель — 5–7 мин на 2 vCPU с прогретой сборкой.

### 5.2. (b) Nightly / по требованию

| Что | Тестов | Время | Команда |
|---|---:|---:|---|
| `bt_training` сетки/отчёты/детерминизм | 9 | ≈525 с | `nextest --profile nightly --run-ignored -E 'not binary(soak)'` |
| `soak` (после починки) | 2 | ≤ 30 с (цель) | там же |
| `qa_driver` полные сценарии (`sp-full`, `cargo-full`, `move-input`, `research-help`, `recorded`, `edge-cases`) | 6 | ≈60 с | nightly (дублируют `ci.sh` стадию 3) |
| `hd_presentation` полный банк/VRAM/soak | ≈10 | ≈45 с | nightly |
| `asset_inventory` манифест | 1 | 21 с | nightly (данные) |
| `art-bank` (`full_bank`, `reproduce`, transport) | 6 | ≈19 с + ≈700 с | отдельный шаг nightly |
| `max-brh-server` | 371 | 3 с | отдельный шаг nightly |
| QA/golden/soak `ci.sh` (стадии 3–4) | — | минуты | релизный гейт |

### 5.3. (c) Дубли / избыточные

| Пары/группы | Дублирование | Экономия |
|---|---|---:|
| `cycle4_report` ↔ `cycle4_seed_determinism` | детерминизм повторяет 40 матчей, уже сыгранных в сетке отчёта | ≈54 с |
| `cycle5_report` ↔ `cycle5_tournament_determinism` | 4 матча из той же турнирной сетки | ≈8 с |
| `cycle6_long_soak_report` ↔ `cycle6_long_soak_determinism` | 2 прогона seed 0, уже входящего в отчёт (6 прогонов) | ≈22 с |
| `cycle3_scenario_matrix` ↔ `cycle4_report` | Full-режим cycle-3 сетки входит в FoW-сетку cycle-4 | ≈17 с |
| `baseline_vs_builtin` + `strategy_matrix_vs_builtin` ↔ `cycle5_report` | три матрицы «дерево против builtin» на одну и ту же тему | ≈25 с (в CI) |
| `qa_driver` полные сценарии ↔ `ci.sh` стадия 3 (`qa_run` на те же `.qa`) | один и тот же сценарий гоняется дважды — в тесте и в QA-стадии | ≈50 с |
| `hd_presentation` (15) ↔ `max_render` hd-юниты | один и тот же рендер-путь на двух уровнях; 5 тестов ≈ 35 с повторяют друг друга | ≈35 с |
| `asset_inventory` манифест ↔ `art-bank check` | оба сверяют манифест/теги | 21 с (в nightly) |

Важно: nextest запускает **каждый тест отдельным процессом**, поэтому кэш
(`OnceLock`) внутри бинарника не спасёт. Слияние пары в один тест — единственный
способ убрать повторный прогон; иначе это два процесса с двумя сетками.

### 5.4. (d) Flaky / зависающие

| Тест | Симптом | Действие |
|---|---|---|
| `soak::short_headless_soak_completes_and_is_deterministic` | > 49 мин, ход builtin не закрывается | `#[ignore]` + билет; отдельно чинить дефект (P3) |
| `soak::soak_budget_helper_reports_a_fraction_of_the_frame` | зависит от того же пути; 2 хода | `#[ignore]` вместе с первым, вернуть после фикса |
| `net::p2p::tests::gate_*` (4) | тайминг-чувствительны к нагрузке; под полным параллельным прогоном `gate_g` упал на `p2p_tests.rs:985` (guest 11: 5 вместо 6) | уже retries 3; оставить, но не гонять в 3 конфигурациях; разобрать гонку отдельно |
| `ai_turn_timer`, `turn_based`, `presentation_gate` | реальные таймеры/часы | retries 2 (ci) достаточно; следить за nightly |

---

## 6. План

### 6.1. P0 — сегодня (разблокировать CI)

1. **Карантин soak.** Один `#[ignore]` с reason `BLOCKER QA-SOAK-CLOSE-HANG:
   builtin turn does not close in the soak scenario (>49 min for 6 turns); fix
   pending` вместо `cfg_attr(not(has_original_data), ignore)` (дублирование
   атрибута даёт лишь `warning: unused attribute` и сохраняет не тот reason —
   смешивать не нужно). Тест остаётся в дереве как reproducer; в nightly **не**
   запускается до фикса. Билет `QA-SOAK-CLOSE-HANG` завести в
   `max-brh-qa/plans/qa-backlog.md` при исполнении плана.
2. **Разделить набор nextest-профилями** (без правок кода тестов):
   `ci` — без `binary(bt_training)`/`binary(soak)`; `nightly` — всё, тяжёлые
   тесты в `test-group = "heavy"` (`max-threads = 1`), чтобы 39 тестов не
   поднимали 156 потоков.
3. **CI: не гонять полный набор трижды.** default — полный быстрый набор;
   `--features sound` — только звуковые бинарники; `--no-default-features` —
   только `binary(max-brh)` + `main_thread_stack`; остальное — `cargo check`.
4. **Wall-clock предохранитель в `run_soak`**: если суммарное время прогона
   превышает, например, 120 с — `Err` с внятным сообщением (сейчас
   предохранитель кадров даёт до 50 мин).

Ожидание: PR-CI 45–60 мин → **≤ 8 мин** (один прогон) + 2–3 мин feature-конфиги.

### 6.2. P1 — nightly-скрипт и workflow

`max-brh-cicd/scripts/nightly.sh` (bash, как остальные скрипты):

```bash
#!/usr/bin/env bash
# Nightly depth run: heavy AI grids, external projects, full QA/soak.
set -euo pipefail
ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT/max-brh"
cargo nextest run --profile nightly --run-ignored -E 'not binary(soak)'
cargo test --doc
cd "$ROOT/max-brh-server"      && cargo nextest run --workspace --retries 2
cd "$ROOT/max-brh-qa-tools/art-bank" && cargo test --release
cd "$ROOT/max-brh-qa-tools/remaster-encode" && cargo test --release
# P4: soak remains a release gate (ci.sh stage 4/4) until the builtin close-hang is fixed.
```

`.github/workflows/nightly.yml` — `schedule` (03:00) + `workflow_dispatch`;
runner — self-hosted 8+ ядер либо `ubuntu-latest` с `timeout-minutes: 120`;
артефакты — `junit-nightly.xml`, отчёты `max-brh-qa/out/scripted-ai-cycle*/`.
Данные `max-original/` — из кэша/артефакта (как в коммите 357822f1), иначе
nightly теряет половину гейтов.

### 6.3. P2 — слияние дубликатов (1–3 дня, Разработчик + QA)

1. `cycle4_report` + `cycle4_seed_determinism` → один тест: сетка считается один
   раз, детерминизм проверяется повтором одного сида из уже сыгранных.
2. `cycle5_report` + `cycle5_tournament_determinism` → один тест (турнир уже
   содержит все сиды).
3. `cycle6_long_soak_report` + `cycle6_long_soak_determinism` → один тест
   (детерминизм — повтор seed 0 внутри отчёта).
4. `cycle3_scenario_matrix` свернуть в `cycle4_report` как историческую секцию
   (Full-режим уже есть в FoW-сетке).
5. `baseline_vs_builtin` и `strategy_matrix_vs_builtin` — оставить в nightly как
   исторические отчёты, из PR-CI убрать.
6. `qa_driver`: в CI — парсер, падение ассерта, V70 и `sp-full`; полные
   `cargo-full`/`move-input`/`research-help`/`recorded`/`edge-cases` — nightly.
7. `hd_presentation`: в CI — fallback/identity/один terrain; остальные — nightly.
8. В `bt_training` поднять предел `cycle3_workers` (сейчас `clamp(1,4)`) для
   nightly: один тест в `test-group = "heavy"` может занять все ядра.

Ожидаемая экономия: ≈215 с из 644 с быстрого набора; bt в CI — 0 с (nightly).

### 6.4. P3 — дефект soak (обязателен до релиза)

- Воспроизведение: `cargo test -p max_app --test soak
  short_headless_soak_completes_and_is_deterministic` (data present); билет
  `QA-SOAK-CLOSE-HANG`.
- Критерии закрытия: 6 ходов < 5 с, кадров на ход < 5 000 (сейчас ≈50 000),
  оба прогона дают один digest; добавить `max_wall` в `SoakOptions` и проверку
  в тесте.
- До закрытия: тест `#[ignore]` с билетом, soak-гейт релиза — `ci.sh` стадия 4/4
  (100+120 ходов, `release-checklist.md` §2.9); по чек-листу она проходит.
  Владелец решает, остаётся ли она обязательной до фикса дефекта.
- Решение владельца: **не блокировать релиз тестом**, но блокировать релиз
  дефектом (ход ИИ не закрывается) — это P4-гейт, а не «долгий тест».

### 6.5. Предлагаемый `.config/nextest.toml`

```toml
[test-groups.heavy]
max-threads = 1

[profile.ci]
retries = 2
fail-fast = false
junit = { path = "junit.xml", report-skipped = "ignored" }
default-filter = 'not (binary(bt_training) | binary(soak))'

[[profile.ci.overrides]]
filter = 'binary(bt_training) | binary(soak)'
test-group = 'heavy'

[profile.nightly]
retries = 1
fail-fast = false
junit = { path = "junit-nightly.xml", report-skipped = "ignored" }

[[profile.nightly.overrides]]
filter = 'binary(bt_training)'
test-group = 'heavy'
```

Плюс `slow-timeout = { period = "120s", terminate-after = 3 }` в `ci` — чтобы
будущий «тихий» час ловился как падение за 6 мин, а не как зависший job.

### 6.6. Целевые времена

| Lane | Содержимое | Машина | Цель | Сейчас |
|---|---|---|---:|---:|
| PR CI (default) | быстрый набор ≈3280 | 2 vCPU, кэш | **≤ 8 мин** всего | 15–20 мин (×3 конфигурации 45–60) |
| PR CI (sound/headless) | ≈100 тестов + `cargo check` | 2 vCPU | ≤ 3 мин каждая | полный набор ×2 |
| Nightly | + bt 39, art-bank 135, server 371, soak | 16T, данные | **≤ 60 мин** | ≈55 мин только `max-brh` |
| Release | full CI + QA/golden + soak-100/120 + smoke | 8 ядер Docker | **≤ 2 ч** | P8: 566 с (старый набор) |

Бюджет PR-CI после P2: 644 − 215 ≈ 430 с суммы; на 2 vCPU ≈ 4–5 мин + хвост и
сборка ≈ 7–8 мин.

---

## 7. Ответ на вопрос владельца: «так ли нужно такое количество?»

**Да, как покрытие — нужно; как дефолтный CI — нет.** Аргументы:

1. **Количество ≠ стоимость.** 3322 теста оправданы для бит-в-бит порта; но
   41 тест (1.2 %) даёт ≈85 % времени. Проблема не в числе тестов, а в том, что
   эксперименты стоят в одном ряду с гейтами.
2. **Матрицы не дают нового сигнала на коммит.** bt_training детерминирован:
   те же сиды дают те же числа; прогон на каждом коммите — это повторение
   вчерашнего отчёта, а не проверка свойства. Их ценность — при изменении дерева
   решений (редко) и при релизе.
3. **Они уже дублируются.** Пары «отчёт ↔ детерминизм» — это два прогона одной
   сетки; cycle-3 сетка входит в cycle-4; `qa_driver` дублирует `ci.sh`.
   Слияние экономит ≈215 с без потери покрытия.
4. **Три конфигурации умножают, а не углубляют.** `sound`/headless не меняют
   AI/симуляцию; гонять там матрицы — тройная плата за нулевой сигнал.
5. **Nightly сохраняет глубину.** Те же тесты, те же сиды, тот же отчёт; отличие
   только в расписании. Регрессия AI ловится в течение суток, а не за 45 минут
   до merge.
6. **Смоук-представитель в CI обязателен.** Один прогон «1 сценарий × 1 сид ×
   1 режим» (≈2–4 с) проверяет, что путь сетки жив; полная матрица — ночью.
7. **Risk management.** Единственный риск — задержка обнаружения изменения
   баланса/дерева; он покрыт nightly + релизным гейтом и ревью отчётов. Риск
   «CI висит 3 часа и его отключают» — сегодня уже реальность.

---

## 8. Решения владельца / открытые вопросы

1. **Soak:** подтвердить карантин `#[ignore]` + билет и приоритет фикса
   (P4-гейт). Альтернатива — чинить сразу, но тогда PR-CI остаётся красным/
   зависшим на время фикса.
2. **Nightly-runner:** self-hosted 8+ ядер (с данными) или `ubuntu-latest`
   (без данных, часть гейтов skip)? От этого зависит, где лежат `max-original/`
   и артефакты отчётов.
3. **Порог CI:** «≤8 мин» на 2 vCPU или «≤10 мин» на 4 vCPU? Бюджет P2 рассчитан
   на 8 мин.
4. **Пороговые значения M1–M5** для bt-сеток (`scripted-ai-training.md` §5) — до
   их фиксации сетки остаются отчётами, а не гейтами; это усиливает аргумент за
   nightly.
5. **Судьба `baseline_vs_builtin`/`strategy_matrix`** — исторические отчёты или
   живые гейты? Предложение: nightly, без порогов в PR.

---

## Приложение A. Команды воспроизведения

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cd max-brh

# инвентаризация
cargo nextest list --workspace

# быстрый набор, изолированные времена (JUnit: target/nextest/ci/junit.xml)
cargo nextest run --workspace -E 'not binary(soak) and not binary(bt_training)' `
  --test-threads 1 --retries 0 --profile ci --no-fail-fast

# bt_training целиком с настройками CI (эффект переподписки)
cargo nextest run -p max_drivers -E 'binary(bt_training)' --retries 0 --profile ci

# один тяжёлый тест
cargo nextest run -p max_drivers -E 'test(=cycle4_report)' `
  --test-threads 1 --retries 0 --profile ci

# soak (осторожно: до фикса может идти > 49 мин)
cargo nextest run -p max_app -E 'binary(soak)'

# внешние проекты
cd ../max-brh-server;            cargo nextest run --workspace
cd ../max-brh-qa-tools/art-bank; cargo test --release
```

## Приложение B. Сырые данные и оговорки

- `max-brh-qa/out/test-audit-2026-12-04/` — JUnit/логи замеров:
  `fastsuite.junit.xml` (3281 run + 6 skip), `bt_parallel.junit.xml` (39 тестов,
  298.6 с), `bt-serial-results.csv` (19 тяжёлых по отдельности),
  `full_parallel.log` (полный набор без soak, 16 потоков), `server.log`,
  `artbank-*.log`.
- Времена — debug-профиль, warm build, retries=0; на CI-раннере с 2 vCPU они
  выше (нижняя граница — сумма/2). JUnit фиксирует **время теста**, не сборки.
- `max_app::soak` остановлен принудительно; JUnit для него не сформирован —
  зафиксировано «> 49 мин» по стенным часам.
- `art-bank::reproduce` на этом checkout пропускается (нет
  `max-brh-assets/hd/sources_x4`); цифра ≈700 с — замер владельца на машине с
  замороженным банком.
