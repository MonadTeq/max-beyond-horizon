# Профилирование: Tracy и RenderDoc

Версия 1.0 · 2026-11-28. Решение владельца: инструментация — **Tracy**
(зоны в горячих путях, фрейм-граф) и **RenderDoc** (покадровый разбор GPU-пути
презентации). Документ описывает фичу `profile-tracy`, включение, чтение
фрейм-графа, снятие кадра RenderDoc, связь с `hd_frame_bench` и правило
«профиль не меняет поведение».

## Резюме

| Вопрос | Решение |
|---|---|
| Клиент | `tracy-client` 0.19 (крейт `tracy-client-sys` 0.31, клиент Tracy **0.15.0**, протокол 83) |
| Фича | `profile-tracy` в `max_core`, `max_render` и `max_app` (`max_app` форвардит в оба) |
| Обёртки | `max_core::tracy` + макросы `tracy_zone!` / `tracy_frame!`; без фичи — пустое раскрытие |
| Включение | флаг `--tracy` **или** `MAXBRH_TRACY=1`; без них клиент не стартует |
| Сбор | `cargo build -p max_app --features profile-tracy` (GUI), `--no-default-features` (headless) |
| Сервер | Tracy.exe 0.15.0, `localhost:8086` (broadcast только loopback, on-demand) |
| GPU-путь | SDL3 GPU → Vulkan/SPIR-V при `--aa fxaa|smaa`; `--aa off` — Canvas |
| Бенч | `hd_frame_bench` меряет **CPU-кадр** `S` и VRAM; `gpu_aa --bench` — GPU-цепочку AA (Off/FXAA/SMAA) при `S=2/4` |
| GPU-зоны | `canvas.*` / `gpu.*` — CPU-сторона пассов; GPU-таймстемпов SDL3 не даёт (см. «GPU-нагрузка презентации») |
| GPU-нагрузка | измерена внешне (`GPU Engine` per-pid): upload кадра — источник; исправлено пропуском одинаковых кадров |

## Правило: профиль не меняет поведение

Инструментация — **наблюдение**. Она не читает и не пишет поля симуляции, не
вводит зависимости от времени и не меняет порядок вызовов:

1. **Без фичи — ноль.** `tracy-client` — optional-зависимость, в обычную
   сборку не входит. Макрос `tracy_zone!` в сборке без фичи раскрывается в
   пустоту (аргумент — литерал, ничего не вычисляется): нет ни чтения часов, ни
   ветки, ни сокета. Поведение и детерминизм прежние.
2. **С фичей — клиент только по флагу.** Зоны скомпилированы, но клиент не
   запущен, пока не передан `--tracy` (или `MAXBRH_TRACY=1`): каждая зона стоит
   одного атомарного чтения (`Client::running()` → `None`).
3. **On-demand.** Даже запущенный клиент ничего не собирает, пока не подключится
   Tracy.exe (`ondemand`): накладные расходы вне сессии профилирования
   минимальны.
4. **Ничего из состояния.** `snapshot_bytes`, `state_digest` и CRC пакета 45 не
   знают о зонах: зоны — это `RAII`-обёртки вокруг вызовов, а не данные
   симуляции. Гейты детерминизма (`phase5_ai_determinism`, `presentation_gate`,
   golden 1:1) остаются зелёными без фичи и с фичей.
5. **Проверка «до/после».** Один и тот же прогон с `--tracy` и без печатает
   одинаковый `state_digest`/`replay_crc` (см. «Проверки» ниже).

Отсюда правило для агентов: **профилировочные обёртки нельзя использовать для
ветвлений, счётчиков поведения или изменения данных**. Зона — только граница
времени.

## Tracy: сборка и запуск

### Сборка

```sh
# GUI-клиент с зонами (default features: sdl-from-source + sound)
cargo build -p max_app --features profile-tracy

# headless (CI/сервер/--demo) с зонами
cargo build -p max_app --no-default-features --features profile-tracy

# только проверка типов
cargo check -p max_core -p max_app --features profile-tracy
```

`profile-tracy = ["dep:tracy-client"]` в `max_core`;
`profile-tracy = ["max_core/profile-tracy"]` в `max_app` — одна фича
инструментирует оба слоя и один клиент на процесс.

Особенности сборки:

- `tracy-client-sys` компилирует C++-клиент Tracy, поэтому нужен C++-компилятор:
  MSVC (`cl.exe` из Visual Studio Build Tools — он же нужен и для линковки
  Rust-сборки `*-pc-windows-msvc`) на Windows, `gcc`/`clang` на Linux. Это цена
  **только** профилировочной сборки.
- Включены фичи `enable`, `ondemand`, `broadcast`, `only-localhost`;
  **не** включены `flush-on-exit` (он ждал бы сервер до бесконечности при
  выходе), `crash-handler` (не перехватываем падения игры) и системный
  трейсинг (ETW/context-switch — не нужен и тяжелее).
- Тот же бинарник `max-brh.exe`; отдельного «профилировочного» имени нет.

### Запуск

```sh
# Tracy.exe 0.15.0 запущен заранее — запись начнётся с подключения сервера
max-brh.exe --tracy

# то же через окружение (удобно для --demo/--new-game и примеров)
MAXBRH_TRACY=1 max-brh.exe --demo max-original/SAVE1.CAM --turns 5

# HD-кадр (CPU-тяжёлый путь ремастера) + GPU-сглаживание
max-brh.exe --hd --aa fxaa --tracy
```

- `--tracy` принимается **любой** сборкой: без фичи печатается
  `TRACY: сборка без feature profile-tracy — профилирование недоступно` и
  прогон продолжается (это не ошибка запуска).
- `MAXBRH_TRACY` понимает `1`/`true`/`yes`/`on` (регистр не важен), как
  `MAX_TICK_PROFILE` у `max_app::profile`.
- Флаг работает во всех режимах (`--ui`, `--demo`, `--new-game`, `--connect`,
  `--host`): клиент стартует в `main` до первого кадра. Фрейм-маркеры ставят
  GUI-цикл (`run_ui`) и циклы сессии (`UiSessionSink`/`WindowSink` для
  `--connect --sdl`); в полностью headless-режимах (`--demo`, `--new-game`,
  `--host` без окна) кадров нет, Tracy покажет только зоны.

### Tracy.exe: подключение

1. Скачать Tracy 0.15.0 (протокол 83) и запустить `Tracy.exe` **до** игры, если
   нужна запись с первого кадра: `ondemand` начинает собирать данные с момента
   подключения сервера, более ранние кадры не сохраняются.
2. В списке клиентов Tracy появится локальный процесс (`max-brh.exe`), нажать
   **Connect**. Клиент анонсируется только на loopback (`only-localhost`), порт
   **8086/TCP** (сервер подключается к клиенту).
3. Если список пуст — **Connect to client** → `127.0.0.1` (порт `8086`).
   Пустой список обычно означает: игра запущена без `--tracy`, сборка без фичи,
   либо брандмауэр режет loopback-UDP анонс (ручное подключение работает).
4. Трасса читается **онлайн**. `flush-on-exit` выключен: остаток буфера при
   выходе процесса может не дойти до сервера, поэтому запись нужно вести до
   завершения игры.

### Как читать фрейм-граф

- **Frame graph** («Frames») — по одному кадру на `tracy_frame!()`. Маркер
  ставится в конце нарисованной итерации главного цикла (после `present`), то есть
  кадр включает и `pacer.wait()` (сон до 60 Гц). Поэтому «время кадра» в графе
  ≈ 16.7 мс на 60 Гц — это **стенные** часы, а не стоимость работы. Стоимость
  смотреть по зонам внутри кадра, а не по высоте кадра; всплески кадра = кадр, не
  уложившийся в бюджет.
- **Timeline** — вложенность зон. Один кадр GUI-пути:
  `App::tick` → (`GameUniverse::tick` → `GameState::tick` → `process_orders`,
  `check_reactions`, зоны `TaskManager::*`) и рядом
  `update_visual_units`, `render_frame_1_1`/`render_frame_hd`, `present`.
- **Statistics** — агрегат по зонам (total/avg/count): удобно, чтобы найти
  доминирующую зону за десятки кадров, не разглядывая таймлайн.
- **Потоки.** Симуляция однопоточная (`max_core` запрещает потоки), рабочие
  зоны — на `main`; служебный поток клиента Tracy данных игры не содержит.
- **Сеть.** Зоны `barrier_45_crc`/`barrier_52_end_turn` видны только в сетевой
  партии; в локальной их нет. Ожидание барьеров — это пустое время между
  кадрами, а не «дорогая зона».

### Зоны

| Зона | Где | Что измеряет |
|---|---|---|
| `GameUniverse::tick` | `max_core::universe` | весь шаг фасада: правила, барьер-факты, события шага, transport plan |
| `GameState::tick` | `max_core::game` | тик правил: path results, команды, orders, реакции/конец хода |
| `process_orders` | `max_core::game` | обход пяти списков юнитов (`UnitsManager_ProcessOrders`) |
| `check_reactions` | `max_core::game` | `Ai_CheckReactions` (реакции ИИ) |
| `TaskManager::execute_reminders` | `max_core::ai::task_manager` | очередь `priority`/`normal`/`deferred` напоминаний |
| `TaskManager::check_computer_reactions` | `max_core::ai::task_manager` | проверка реакций задач компьютера |
| `TaskManager::find_task_for_unit` | `max_core::ai::task_manager` | подбор задачи юниту (`FindTaskForUnit`) |
| `TaskManager::begin_turn` / `end_turn` | `max_core::ai::task_manager` | планирование начала/конца хода команды |
| `barrier_45_crc` | `max_core::universe` | степпер `step_crc_barrier` (пакет 45) |
| `barrier_52_end_turn` | `max_core::universe` | степпер `step_end_turn_barrier` (пакет 52) |
| `App::tick` | `max_app` | тик приложения: фасад + звуки + автоселект |
| `update_visual_units` | `max_app` | презентационное состояние кадра (позиции, анимации) |
| `render_frame_1_1` | `max_app::render` | кадр 640×480 (pixel-perfect) |
| `render_frame_hd` | `max_app::render` | кадр 640·S×480·S (ремастер) |
| `present` | `max_app` (bin) | выбор кадра (`hd_buffer`/1:1) + `SdlWindow::present`: Canvas-upload или GPU-FXAA + blit |
| `canvas.frame` | `max_render::sdl_window` | весь Canvas-путь `aa = Off`: upload + clear/copy + present |
| `canvas.upload` | `max_render::sdl_window` | `SDL_UpdateTexture` кадра в streaming-текстуру (дорогая часть, см. «GPU-нагрузка презентации») |
| `canvas.skip` | `max_render::sdl_window` | кадр байт-в-байт равен уже загруженному — upload пропущен (счётчик зоны против `canvas.upload` = доля одинаковых кадров) |
| `canvas.blit` | `max_render::sdl_window` | `clear` окна + `SDL_RenderCopy` кадра в content-rect |
| `canvas.present` | `max_render::sdl_window` | `SDL_RenderPresent` (swapchain-презент Canvas-пути) |
| `gpu.frame` | `max_render::gpu_present` | весь GPU-кадр `aa != Off`: swapchain + upload + AA + blit + submit |
| `gpu.swapchain` | `max_render::gpu_present` | `wait_and_acquire_swapchain_texture` (точка ожидания композитора) |
| `gpu.upload` | `max_render::gpu_present` | copy pass `RgbaBuffer` → source-текстура (через transfer buffer) |
| `gpu.fxaa` | `max_render::gpu_present` | render pass FXAA (fullscreen triangle) |
| `gpu.smaa.edge` / `.blend` / `.neighbor` | `max_render::gpu_present` | три прохода SMAA по отдельности |
| `gpu.blit` | `max_render::gpu_present` | blit AA-таргета в swapchain content-rect (с очисткой полей) |
| `gpu.submit` | `max_render::gpu_present` | submit command buffer (+ fence wait в bench-режиме) |

Пример для CLI-утилит и примеров: `hd_frame_bench` с `MAXBRH_TRACY=1` даёт
кадры и зону `render_frame_hd` на каждый измеряемый кадр.

## Производительность AA и бенч `gpu_aa --bench`

`hd_frame_bench` меряет **CPU-кадр** и от `aa` не зависит (`gpu-aa-design.md`), а
`present` в окне троттлится композитором Windows до частоты дисплея — поэтому
стоимость AA-прохода измеряется отдельным инструментом:

```sh
cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- --bench
```

Как устроен замер (`examples/gpu_aa.rs`, bench-режим `SdlWindow`):

- кадр `640·S × 480·S` (синтетическая геометрия гейта) загружается в текстуру и
  прогоняется через AA-цепочку **offscreen** (без swapchain): композитор не
  участвует, поэтому видна реальная стоимость;
- каждая запись **ждёт fence** (`SDL_SubmitGPUCommandBufferAndAcquireFence` +
  `SDL_WaitForGPUFences`), т.е. время кадра — это GPU-работа, а не submit;
- цепочка повторяется `BENCH_REPEATS = 64` раза в одном command buffer, и
  стоимость цепочки считается как `(mode − reference) / 64`: загрузка кадра
  (она одинакова у всех режимов) не размывает разницу;
- `reference` — тот же upload + submit без AA-прохода (GPU-эталон; в игре
  `aa = Off` идёт через Canvas, но для выделения стоимости прохода нужен
  одинаковый путь).

Замер на референс-машине (RTX 3080 Ti + Intel UHD 630, release, 20 кадров/ячейка,
3–5 прогонов). Разброс — шум замера: у FXAA один проход близок к полу
разрешения таймера, поэтому его `S=4`-значение гуляет до ~0,08 мс; у SMAA
три прохода, и цепочка стабильна в пределах ±10 %:

| S | режим | кадр (upload+AA), мс | AA-цепочка, мс | доля | кадров/с (только output-путь) | один проход, мс |
|---|---|---|---|---|---|---|
| 2 | off (GPU reference) | 1,57–1,69 | 0 | — | — | — |
| 2 | FXAA (1 проход) | 1,57–1,77 | 0,031–0,035 | 1,6–2,3 % | 565–663 | 0,031–0,035 |
| 2 | SMAA (3 прохода) | 1,61–1,87 | 0,134–0,140 | 7,2–8,7 % | 534–620 | 0,045–0,047 |
| 4 | FXAA | 5,32–5,99 | 0,032–0,082 | 0,6–1,5 % | 163–188 | 0,032–0,082 |
| 4 | SMAA | 5,40–6,13 | 0,158–0,166 | 2,6–2,9 % | 163–185 | 0,053–0,055 |

Выводы для гейта:

- **AA-проход не роняет fps ниже разумного порога.** При `S=2` цепочка SMAA —
  **0,14 мс** (0,8 % бюджета 16,67 мс), FXAA — 0,03 мс. CPU-кадр `S=2` по
  `hd_frame_bench` — **18,95 мс (52,8 fps)**; вклад SMAA переводит расчётный
  темп в **≈52,4 fps**, т.е. порог **≥ 50 fps** выполнен с запасом. При `S=4`
  CPU-кадр 66,38 мс (15,1 fps) — узкое место CPU, AA добавляет 0,16 мс
  (≈15,0 fps), то есть режим остаётся CPU-ограниченным, как и записано в R0.
- `frame ms` в таблице — это **output-путь** (upload + AA + submit), а не
  игровой кадр: `frame fps` — потолок самого пути вывода, а не игры.
- Попиксельная проверка пасса (края сглажены, плоские участки байт-в-байт):
  `gpu_aa --aa off|fxaa|smaa --dump <файл.ppm>` выгружает AA-таргет; сравнение
  дампов на `S=2` даёт 0,10 % изменённых пикселей у FXAA и 1,10 % у SMAA,
  плоские блоки — **байт-в-байт**, смещения кадра нет (лучшее совмещение —
  `(0,0)`).

### Бенч блума (замер 2026-12-05, расширенные маски)

Свечение (`bloom-design.md`) — семь дополнительных проходов: две цепочки масок
(огонь+бирюза+топливо и вспышки), четыре blur и композит
(`gpu_aa --bench`, второй раздел таблицы). Ячейки: `off + bloom`,
`fxaa + bloom`, `smaa + bloom`, худший случай базы (`radius 4`,
`intensity 100 %`) и худший случай вспышки/топлива (`flash radius 4`,
`flash intensity 100 %`, `fuel 100 %`). Метод замера отличается от AA-таблицы:
цепочка повторяется 64 раза в одном `present_offscreen`, а стоимость одной
цепочки — `(t₆₄ − t₁)/63`, поэтому дорогая загрузка кадра (одинаковая у обоих
замеров) сокращается, а дрейф частот GPU между ячейками не попадает в число (в
AA-таблице разница двух ячеек с загрузкой на этом масштабе времени тонет в
шуме: разброс между прогонами достигал 1,8×).

Замер на референс-машине (RTX 3080 Ti, release, 20 кадров/ячейка):

| S | ячейка | база радиус/сила | вспышка радиус/сила | топливо, % | цепочка блума, мс | один проход, мс | от бюджета 0,5 мс |
|---|---|---|---|---|---|---|---|
| 2 | off + bloom | 2 / 50 % | 3 / 80 % | 30 % | 0,0606 | 0,0087 | 12,1 % |
| 2 | fxaa + bloom | 2 / 50 % | 3 / 80 % | 30 % | 0,0629 | 0,0090 | 12,6 % |
| 2 | smaa + bloom | 2 / 50 % | 3 / 80 % | 30 % | 0,0648 | 0,0093 | 13,0 % |
| 2 | smaa + bloom (база, худший случай) | 4 / 100 % | 3 / 80 % | 30 % | 0,0636 | 0,0091 | 12,7 % |
| 2 | smaa + bloom (вспышка/топливо, худший случай) | 2 / 50 % | 4 / 100 % | 100 % | 0,0647 | 0,0092 | 12,9 % |
| 4 | off + bloom | 2 / 50 % | 3 / 80 % | 30 % | 0,1770 | 0,0253 | 35,4 % |
| 4 | fxaa + bloom | 2 / 50 % | 3 / 80 % | 30 % | 0,1754 | 0,0251 | 35,1 % |
| 4 | smaa + bloom | 2 / 50 % | 3 / 80 % | 30 % | 0,1756 | 0,0251 | 35,1 % |
| 4 | smaa + bloom (база, худший случай) | 4 / 100 % | 3 / 80 % | 30 % | **0,1893** | 0,0270 | **37,9 %** |
| 4 | smaa + bloom (вспышка/топливо, худший случай) | 2 / 50 % | 4 / 100 % | 100 % | 0,1820 | 0,0260 | 36,4 % |

Выводы:

- **Гейт ≤ 0,5 мс при `S = 4` выполнен с запасом 2,6×** (худший случай —
  0,189 мс; дефолты — 0,175 мс). При 200 fps лимитер даёт
  200 × 0,189 мс = 3,8 % секунды GPU на `S = 4` и 1,3 % на `S = 2` —
  CPU-бюджет кадра и `hd_frame_bench` не меняются (блум — только GPU-проходы).
- Две цепочки стоят ~1,7× одной: к четырём старым проходам добавились bright
  вспышки и её пара blur; композит подорожал на один сэмплер маски.
- Стоимость почти не зависит от AA-режима и от силы (50 % против 100 %,
  30 % против 100 %): число тапов 7→25 компенсируется ¼-разрешением —
  стоимость определяется проходами, а не настройками пользователя. VRAM —
  +5,86 МиБ (`S = 2`) / +23,44 МиБ (`S = 4`) транзитных таргетов (строка лога
  `SDL: bloom: targets …`).
- Попиксельная проверка (`--dump`, `S = 2`, `aa = off`): свечение добавляет
  мягкий ореол только у эмиссивных блоков (база/вспышка/топливо), серые блоки
  дыма, плоские участки, фон и внутренность фигур — **байт-в-байт**; ни один
  пиксель не темнеет (аддитивный композит). Ореол одного огня занимает ~1 %
  кадра, у `S = 2` и `S = 4` совпадает по размеру и по пику (+13/255 при 50 %).

### Лимит 200 fps

Главный цикл (`max_app::presentation`) содержит два независимых ожидания:
`FramePacer::at_60hz()` (каденс отрисовки) и `FrameLimiter::at_max_fps()`
(`MAX_RENDER_FPS = 200`) — жёсткий потолок: два нарисованных кадра не могут быть
ближе 5 мс, независимо от пути цикла. Лимитер не трогает симуляцию: шаги даёт
`FixedStepClock`, поэтому `snapshot`/CRC не зависят от потолка.

Замер: `max-brh.exe --ui --hd --aa smaa --fps` печатает раз в 60 кадров

```text
UI: PRESENT: frames=420 avg=17.56ms max=399.41ms over_16.67ms=195 fps=60.1 max_fps=81.2 over_200fps=0 …
```

`fps` — измеренный темп (среднее по интервалам), `max_fps` — самый быстрый
интервал, `over_200fps` — число кадров выше потолка (гейт: **0**). Первый кадр
прогона и первый кадр после возврата фокуса в статистику не входят: у них нет
реального интервала (там `last_frame` сбрасывается).

## GPU-нагрузка презентации (замер 2026-11-30)

Владелец сообщил о **чрезмерной нагрузке на GPU** (RTX 3080 Ti) при `aa = Off`
(путь по умолчанию). Замер ниже — ответ на «откуда», исправление и числа
до/после.

### Что можно и нельзя зазонить (ограничение API)

- **SDL3 GPU не имеет timestamp-запросов.** В `SDL_gpu.h` нет ни `SDL_GPUQuery`,
  ни `SDL_GetGPUTimestamp` (есть только `SDL_GPUFence`), а Vulkan-устройство и
  его очередь создаёт и держит SDL (`SDL_ClaimWindowForGPUDevice`); приложение
  их не видит. Поэтому `TracyVkCtxScope`/`new_gpu_context` с настоящими
  GPU-таймстемпами записать **нечем**: `tracy-client` (0.19, `src/gpu.rs`)
  принимает только готовые значения `gpu_timestamp` из API. Фиктивные
  CPU-таймстемпы в GPU-контекст Tracy не отправляются — это была бы подделка
  измерения.
- **Canvas-путь (SDL_Renderer → D3D11 на Windows) не даёт ни пассов, ни
  запросов** — его GPU-стоимость измеряется только суммарно, снаружи.
- Поэтому зоны в Tracy на презентации (`canvas.*`, `gpu.*` в таблице «Зоны») —
  это **CPU-сторона** записи и сабмита каждого прохода (сколько стоит записать
  пасс и submit, где кадр ждёт композитор), а **GPU-время** измерено двумя
  независимыми способами:
  1. **`gpu_aa --bench`** — submit + fence wait, offscreen: время кадра и
     цепочки AA (методика раздела выше; `pass ms` = один проход);
  2. **внешние счётчики Windows `GPU Engine(pid_…engtype_3D)\Utilization
     Percentage`** (1 Гц) на живом клиенте + `nvidia-smi` (utilization,
     power): доля времени, которую 3D-движок занят работой процесса. Оба метода
     дают согласованные числа (upload 4,9 МБ ≈ 1,5–1,7 мс в обоих).

### GPU-время проходов (release, RTX 3080 Ti, fence-waited)

| проход | `S=2` (1280×960) | `S=4` (2560×1920) |
|---|---|---|
| upload кадра (4,9 / 19,7 MiB) + submit | **1,47–1,66 мс** | **5,06–5,81 мс** |
| FXAA (1 проход) | 0,015–0,018 мс | 0,032–0,039 мс |
| SMAA (цепочка 3 прохода) | 0,069–0,073 мс (0,023–0,024/проход) | 0,162–0,166 мс (0,054–0,055/проход) |
| blit + swapchain-презент, Canvas 2560×1440 (PixelArt) | ~0,18 мс (1,08 % движка) | — |
| blit FXAA/SMAA-таргета в swapchain 2560×1440 | входит в 6,3–6,7 % ниже | — |

Вывод: **~90 % GPU-времени презентации — это upload кадра**, а не AA-проходы и
не blit.

### Найденный источник

Абляция (временно отключённый upload, всё остальное на месте), Canvas, 60 fps,
среднее за 8 с по счётчику 3D-движка:

| конфигурация | 3D-движок |
|---|---|
| `1280×960`, upload каждый кадр (как было) | **10,90 %** (~1,8 мс/кадр) |
| `1280×960`, upload отключён | **1,13 %** (~0,19 мс/кадр) |
| `2560×1440` fullscreen, upload каждый кадр | 11,67 % |
| `1280×960`, окно 1920×1440 (blit в 2,25× больше пикселей) | 10,52 % |

Числа не зависят от размера окна/blit и падают в 9,6× при отключении upload —
источник именно upload. Причина в бэкенде: `SDL_UpdateTexture` D3D11-рендерера
**всегда** создаёт промежуточную staging-текстуру размером с кадр, пишет в неё и
делает `CopySubresourceRegion` всей текстуры
(`max-brh-vendor/SDL/src/render/direct3d11/SDL_render_d3d11.c:1517`,
`D3D11_UpdateTextureInternal`); на каждый кадр это staging-аллокация + полная
GPU-копия кадра. Текстура кадра при этом пересоздавалась в каждом `present`
(`create_texture_streaming`), то есть кадр загружался целиком 60 раз в секунду.

Что **не** является источником (проверено):

- **blit/масштаб**: окно 1280×960 и 1920×1440 при одном кадре — 10,90 % против
  10,52 %; fullscreen 2560×1440 — 11,67 %;
- **vsync/режим презента**: Canvas создаётся с `SDL_RENDERER_VSYNC_DISABLED`
  (SDL3 дефолт), клиент идёт ровно 60 fps, `over_200fps=0` — троттлинга нет;
- **частота кадров**: 60 fps (пейсер), потолок 200 fps не достигается;
- **AA не на том разрешении**: AA идёт в разрешении кадра (`S`), а не окна;
  проходы стоят 0,02–0,07 мс (см. таблицу выше);
- **переиспользование текстуры само по себе**: вариант «одна текстура,
  `UpdateTexture` каждый кадр» оказался **хуже** — 18,54 % против 10,90 %:
  запись в текстуру, которую ещё читает blit предыдущего кадра, — WAR-конфликт
  на discard, драйвер ждёт. Пересоздание текстуры конфликта не создаёт.

### Исправление

В обоих путях презентации пропускается **повторная загрузка байт-в-байт
одинакового кадра** — ранее загруженные пиксели уже дают ровно ту же картинку:

- `SdlWindow::present_canvas` (aa = Off): две постоянные frame-текстуры
  (ping-pong, чтобы upload не попадал в текстуру, которую читает blit
  предыдущего кадра) + сравнение кадра с уже загруженным
  (`uploaded_frame`). `clear` + `copy` + `present` выполняются **каждый** кадр,
  так что swapchain, letterbox, восстановление/перекрытие окна ведут себя как
  раньше; пропадает только лишний upload. Смена размера кадра пересоздаёт
  Canvas-бэкенд, поэтому пара текстур не копится по разрешениям (`S=4` — 19,7
  МиБ каждая). Требует фичи `unsafe_textures` у `sdl3` (в вендор-форке): она
  убирает лайфтайм `Texture<'creator>`, чтобы текстуру можно было хранить рядом
  с её создателем; SDL уничтожает её вместе с рендерером, `Texture::destroy`
  не вызывается (в крейте запрещён `unsafe`).
- `GpuPresenter::present_frame` (aa = FXAA/SMAA): то же сравнение до
  upload + AA-проходов; AA-таргет уже содержит результат для тех же пикселей,
  поэтому blit + submit повторяются без изменений картинки.

### Числа до/после (один и тот же прогон: `--ui`, intro, 60 fps, 8 с, среднее)

| конфигурация | было, 3D-движок | стало | Δ |
|---|---|---|---|
| `1280×960`, `aa off` (Canvas) | 10,90 % (~1,82 мс/кадр) | **5,0–5,5 %** (~0,83–0,91 мс/кадр) | −50…−54 % |
| `2560×1440` fullscreen, `aa off` | 11,67 % (~1,95 мс/кадр) | **6,9–7,1 %** (~1,14–1,18 мс/кадр) | −39…−41 % |
| `2560×1440` fullscreen, `aa fxaa` | 8,02 % | **6,30 %** | −21 % |
| `2560×1440` fullscreen, `aa smaa` | 8,99 % | **6,69 %** | −26 % |
| статичный экран (меню), `1280×960` | — | **0,76 %** | — |
| статичный экран (меню), `2560×1440` | — | **1,08 %** | — |

Доля одинаковых кадров (счётчик `canvas.skip` против `canvas.upload`) зависит от
экрана: 80 % в интро, 98–100 % в статичном меню; в этой доле и лежит выигрыш.
Проверка «путь изменившегося кадра не стал медленнее»: при принудительном upload
каждого кадра ping-pong даёт **10,62 %** против 10,90 % у старого
create-per-frame — регрессии нет, а пересоздание текстуры (лишние ~120 МиБ
отложенных аллокаций VRAM) убрано.

Картинка не меняется по построению: пропускается только загрузка тех же самых
байт, пиксели в текстуре и blit те же (проверено скриншотом окна и golden 1:1,
который вообще не касается презентации).

### Как повторить

```sh
# 1. per-pass GPU-время (upload / FXAA / SMAA): offscreen, fence wait
cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- --bench

# 2. живой клиент: занять окно и снять нагрузку с процесса (PowerShell, 1 Гц)
#    счётчик Windows GPU Engine по pid клиента; было/стало считается по этому CSV
typeperf "\GPU Engine(pid_<PID>*)\Utilization Percentage" -sc 8 -si 1 -o gpu.csv -y

# 3. Tracy: состав кадра и доля пропущенных upload (count `canvas.skip`)
max-brh.exe --ui --fps --tracy
```

## RenderDoc: покадровый разбор презентации

RenderDoc нужен там, где Tracy показывает только стенное время `present`:
форматы, draw call'ы, пассы, letterbox и реальную GPU-работу.

### Два пути вывода (`max_render::sdl_window`)

| Режим | Бэкенд | Что в кадре |
|---|---|---|
| `--aa off` (и всегда при `S=1`) | SDL3 **Canvas** (`SDL_Renderer`) | upload кадра в streaming-текстуру + `copy` в окно с nearest; API выбирает SDL (на Windows обычно D3D11) |
| `--aa fxaa` / `smaa` (только `S>1`) | SDL3 **GPU API**, устройство создано под SPIR-V → **Vulkan** | copy pass (upload), render pass FXAA (fullscreen triangle), blit в swapchain `content_rect` с очисткой полей, submit |

`aa` — параметр слоя вывода, не рендера: кадр `640·S × 480·S` один и тот же,
различается только последний проход. При `S=1` режим принудительно `off`
(`settings::resolve`), поэтому 1:1-путь в GPU не заходит. Если устройства/шейдера
нет, печатается `SDL: GPU-сглаживание недоступно (…) — сглаживание переключено
на off` и кадр идёт через Canvas.

### Как снять кадр

1. Собрать GUI (`cargo build -p max_app`, release для честного кадра).
2. В RenderDoc: **Launch Application** → Executable `max-brh.exe`, Working
   Directory — корень репозитория/`max-brh` (чтобы нашлись `max-original` и
   `settings.jsonc`), Command line:
   `--ui --hd --aa fxaa` (Vulkan-путь) или `--ui --aa off` (Canvas-путь).
   Запускать **из RenderDoc**: SDL грузит `vulkan-1.dll`/`d3d11.dll` динамически,
   инъекция работает при старте процесса, attach к уже запущенному окну для
   Vulkan ненадёжен.
3. Дать игре дойти до кадра партии, нажать **F12** (или *Capture Frame(s)
   Immediately*). Для конкретного кадра — *Capture Frame N* / задержка захвата.
4. Открыть захват: **Event Browser** → найти `vkQueuePresentKHR` (Vulkan) или
   present Canvas-бэкенда, раскрыть command buffer.

### Что смотреть (Vulkan / SDL_gpu)

- **Пассы.** В одном command buffer `GpuPresenter::present`: copy pass
  (upload `RgbaBuffer` → source texture `R8G8B8A8_UNORM`), render pass с
  `fxaa.frag` (один fullscreen-triangle draw), blit в swapchain по `content_rect`
  (`B8g8r8a8Unorm`) с очисткой полей (letterbox). Пасса FXAA **не должно быть**
  при `aa=off`.
- **Текстуры.** Source/aa-текстура — кадр `640·S × 480·S`; swapchain-образ —
  тот же кадр в `content_rect` и чёрные поля по краям. Смотреть Texture Viewer:
  цвет, отсутствие вертикального флипа, целочисленный nearest-апскейл.
- **Пайплайн.** SPIR-V шейдеры (`fxaa.vert/frag`), раскладка ресурсов SDL3 GPU
  для SPIR-V (`set 2` — сэмплеры, `set 3` — uniform-блок), 16-байтный
  uniform (`FXAA_LUMA_THRESHOLD = 1/32`). Тексельный шаг шейдер берёт из
  `textureSize()`, а не из uniform.
- **Ориентация.** Viewport SDL3 GPU флипнут (`y=+1` — верх, `gpu-aa-design.md`);
  если Texture Viewer показывает кадр вверх ногами — это состояние viewport, а не
  баг кадра.
- **Чего в захвате нет.** HD-слои (тайлы/спрайты/шрифты) декодируются на CPU в
  `max_assets`/`max_app::hd`; в VRAM лежат только кадровые текстуры и swapchain.
  Искать «загрузку HD-ассетов» в GPU-захвате бессмысленно — это CPU-путь.

### Что смотреть (Canvas)

- Бэкенд SDL_Renderer: один upload кадра и `copy` в окно, без FXAA-пасса;
  кадр побайтово равен выходу `App::render_frame` (или `hd_buffer` в HD).
- Полезно как эталон: `aa=off` в HD и `S=1` — исторический путь; любые
  отличия от него в GPU-пути при `aa=off` — регрессия (гейт
  `the_hd_frame_is_the_current_hd_frame`).

## Связь с `hd_frame_bench.rs`

`hd_frame_bench` (`crates/max_app/examples/hd_frame_bench.rs`) — headless-замер
**CPU-кадра** ремастера: `App::render_frame_hd` в цикле, median/mean/fps/бюджет
60 Гц и VRAM-квота `HdStats` (`HD-BENCH …`). Он **не** вызывает `present`, не
создаёт окно и не зависит от `aa` — поэтому GPU-проход и блит в нём не видны
(это зафиксировано в `remaster-hd.md` §R7 и `gpu-aa-design.md`).

| Инструмент | Отвечает на вопрос |
|---|---|
| `hd_frame_bench` | сколько стоит CPU-кадр `S` (медиана/среднее/fps/бюджет) и влезает ли VRAM в квоту |
| `gpu_aa --bench` | сколько стоит GPU-цепочка AA (`Off`/FXAA/SMAA) при `S=2/4` и какой fps даёт output-путь |
| Tracy | из чего состоит кадр: доли `render_frame_hd`/`render_frame_1_1`, `update_visual_units`, `App::tick`, `GameState::tick` |
| RenderDoc | что делает GPU в `present`: пассы, форматы, draw call'ы, letterbox |

Команды (один и тот же кадр, четыре ответа):

```sh
# число: CPU-кадр S=2, без окна
cargo run -p max_app --no-default-features --release --example hd_frame_bench -- \
    --scale 2 --frames 30

# стоимость AA: FPU-цепочки Off/FXAA/SMAA при S=2 и S=4 (нужен GPU)
cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- --bench

# атрибуция: те же кадры как зоны `render_frame_hd` + фрейм-маркеры
MAXBRH_TRACY=1 cargo run -p max_app --no-default-features --release \
    --features profile-tracy --example hd_frame_bench -- --scale 2 --frames 30

# GPU: живой клиент, `aa=fxaa`, кадр из RenderDoc
cargo run -p max_app --release -- --ui --hd --aa fxaa --tracy
```

Порядок разбора типичной проблемы: сначала `hd_frame_bench` (укладывается ли
CPU-кадр в бюджет), затем Tracy (какая зона съедает время), затем RenderDoc
(если виноват GPU-проход `present`, а не CPU-кадр). Debug-сборка бенча на
порядок медленнее — числа R0 (`~21 мс` при `S=2`, `~83 мс` при `S=4` в CPU-пути)
получены release-сборкой.

## Проверки

```sh
# обычная сборка: без фичи, поведение прежнее
cargo check --workspace

# профилировочная сборка
cargo check -p max_core -p max_app --features profile-tracy
# то же для крейта презентации (зоны canvas.*/gpu.*)
cargo check -p max_render --features sdl-from-source,profile-tracy

# детерминизм/golden без фичи (обязательный гейт)
cargo nextest run -p max_core -p max_app --no-default-features

# smoke: клиент стартует без сервера и не падает; digest тот же, что без --tracy
# (обе команды — на профилировочной сборке)
max-brh.exe --demo max-original/SAVE1.CAM --turns 2 --tracy
max-brh.exe --demo max-original/SAVE1.CAM --turns 2
```

Гейты обёрток: unit — `max-brh/crates/max_core/src/tracy_tests.rs` (без фичи
`is_compiled() == false`, зона не меняет обёрнутый код, включая ранний `return`,
клиент не запущен до `start()`); интеграционный —
`max-brh/crates/max_core/tests/profile_tracy.rs` (тот же сценарий до и после
`start()` даёт одинаковые `state_digest` и `snapshot_bytes`).

## Ссылки

- `max-brh/crates/max_core/src/tracy.rs` — обёртки и макросы; `Cargo.toml` —
  optional-зависимость и фича.
- `max-brh/crates/max_app/src/main.rs` — `--tracy`/`MAXBRH_TRACY`, зона
  `present`, фрейм-маркер главного цикла.
- `max-brh/crates/max_app/src/render.rs`, `max-brh/crates/max_app/src/lib.rs` —
  зоны кадра и кадра приложения.
- `max-brh/crates/max_render/src/{sdl_window,gpu_present}.rs` — Canvas/GPU-пути
  презентации; `shaders/fxaa.*`.
- `development/remaster-hd.md` §R7, `development/gpu-aa-design.md` —
  HD-пайплайн и GPU-AA; `development/r0-measurements.md` — числа R0.
- `crates/max_app/examples/hd_frame_bench.rs` — CPU-бенч.
