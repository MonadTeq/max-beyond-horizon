# GPU anti-aliasing (FXAA/SMAA) — дизайн и реализация

Версия 1.2 (дизайн Графического программиста · реализация Разработчика) ·
2026-11-30. Заменяет `ssaa-design.md` (устарел).

## Резюме

| Вопрос | Решение |
|---|---|
| Бэкенд | **SDL3 GPU API (`SDL_gpu`)** — уже в вендоре MonadTeq 3.5.0 + в `sdl3` 0.22.1 (`sdl3::gpu`). Не wgpu/glow. |
| Шейдер-язык | GLSL → **SPIR-V** (прекомпиляция, `include_bytes!`), бэкенд Vulkan на Win/Linux. DXIL/MSL — позже. |
| Пайплайн | CPU-кадр `640·S` → upload → **AA-проход(ы)** → blit в swapchain по `content_rect`. |
| Шейдеры | **FXAA** (1 проход) и **SMAA 1x** (3 прохода + LUT `AreaTex`/`SearchTex`) — оба реализованы. |
| Параметр | `AaMode {Off,Fxaa,Smaa}`; `aa` — параметр **слоя вывода**, не рендера. |
| Адаптер | `display.gpu_adapter` + строка `GPU adapter` диалога `Setup`: SDL 3.5 даёт только класс (`high-performance`/`low-power`), имена — из probe-запроса. |
| Fallback | нет устройства/шейдера/swapchain → SDL3 Canvas, `aa→Off` (с логом). |

## Ключевые решения

1. **FXAA/SMAA в разрешении рендер-кадра** (`640·S`), затем blit с фильтром
   режима — не после апскейла.
2. **`aa` — чистый параметр вывода**, не рендера: `render_frame_hd` рисует `S`,
   `SdlWindow::present` выбирает Canvas/FXAA/SMAA.
3. **PixelPerfect (S=1) в GPU-путь не заходит** (байт-в-байт Canvas).
4. **Uniform whole-frame**: сглаживается весь собранный кадр (игра + меню-бар +
   открытый dropdown), а не отдельные слои.
5. CPU-SSAA (`downscale_box`) удалён из презентационного пути и из кода.
6. **SMAA — эталонная реализация** (SMAA 1x, preset HIGH) тремя проходами в
   рендер-разрешении: обнаружение краёв → веса смешивания (LUT) → смешивание
   соседей. LUT — официальные `AreaTex` (160×560 RG8) и `SearchTex` (64×16 R8),
   вкомпилированы как байты; алгоритм — GLSL-ветка `smaa.hlsl`
   (`SMAA_GLSL_4`), см. §«SMAA (фаза 2)».
7. **Адаптер AA-устройства выбирается** (`display.gpu_adapter`, строка
   `GPU adapter` в `Setup`): SDL 3.5 не даёт индекса адаптера, только класс
   (`preferlowpower`), поэтому список — это имена адаптеров, полученные
   пробным созданием устройства каждого класса, а выбор пересоздаёт устройство
   на нужном классе (§«Выбор GPU-адаптера»).

## Реализация (как устроено)

### Слои

| Слой | Модуль | Что делает |
|---|---|---|
| чистый | `max_render::gpu_aa` | `blit_regions` (клип `content_rect` к swapchain), `FxaaParams`, `SmaaParams` (uniform-блоки), `SMAA_*` (проходы/размеры LUT), `FXAA_LUMA_THRESHOLD` |
| чистый | `max_render::gpu_adapter` | класс адаптера, probe-список по именам, разбор `display.gpu_adapter`, fallback |
| SDL | `max_render::gpu_present` | `GpuPresenter`: устройство, текстуры, пайплайны FXAA/SMAA, LUT, проходы, blit, submit, probe адаптеров |
| SDL | `max_render::sdl_window` | выбор бэкенда: `aa=Off` → Canvas, иначе GPU; fallback; `set_gpu_adapter` |
| приложение | `max_app::main::WindowPresentation` | `set_aa`/`apply_gpu_adapter` из CLI/jsonc/меню, кадр всегда `S` |

`GpuPresenter::present(&RgbaBuffer, ScreenGeometry)` за один command buffer:

```text
wait_and_acquire_swapchain_texture
  copy pass:  upload RgbaBuffer → source texture (R8G8B8A8_UNORM, SAMPLER)
  aa = Fxaa:  render pass: fullscreen triangle, FXAA → aa texture
  aa = Smaa:  render pass 1: edge detection → edges
              render pass 2: blending weights (AreaTex/SearchTex) → weights
              render pass 3: neighborhood blending → aa texture
  blit:        aa texture → swapchain, content_rect, CLEAR (letterbox), фильтр S
  submit
```

Шейдеры: `max-brh/crates/max_render/shaders/fxaa.vert`, `fxaa.frag`,
`smaa.vert`, `smaa_edge/blend/neighbor.frag` (GLSL 450, исходники в
репозитории), `smaa.hlsl` (эталонный SMAA 1x как include) и `*.spv`
(прекомпилированные, вкомпилированы через `include_bytes!`). Порядок ресурсов —
конвенция SDL3 GPU для SPIR-V: `set 2` — фрагментные сэмплеры, `set 3` —
фрагментные uniform-блоки; uniform заполняется
`SDL_PushGPUFragmentUniformData(0, …)`.

Тексельный шаг FXAA-шейдер берёт из самой текстуры (`1.0 / textureSize(...)`), а
не из uniform — потеря/неинициализированный uniform тогда ухудшает качество
(порог плоскости `0`), но **не превращает проход в копию кадра**. Сам порог
плоскости (`FXAA_LUMA_THRESHOLD = 1/32`) — единственное содержимое его
uniform-блока. У SMAA uniform — метрики кадра (`1/w, 1/h, w, h`), они же
используются для всех смещений; пороги/шаги поиска — compile-time пресета HIGH.

### Один swapchain на окно (важно)

SDL не разрешает два swapchain на одно нативное окно: рендерер Canvas-пути
занимает окно при создании, и после этого `SDL_ClaimWindowForGPUDevice` падает с
`VK_ERROR_NATIVE_WINDOW_IN_USE_KHR`. Поэтому `SdlWindow` держит **ровно один**
бэкенд:

```rust
enum WindowOutput { Canvas(Canvas<Window>), Gpu { presenter, window }, Idle(Window), Taken }
```

Смена режима освобождает текущий бэкенд (`release_backend`) и создаёт нужный на
следующем кадре; смена разрешения пересоздаёт окно и оставляет его без бэкенда.
`aa=Off` и первый кадр после переключения идут через Canvas.

### SMAA (фаза 2)

`AaMode::Smaa` — **три прохода** в разрешении кадра, каждый — fullscreen-треугольник
(`smaa.vert`, тот же `draw_primitives(3,1,0,0)`):

```text
source ──smaa_edge.frag──▶ edges   (RGBA8; R = горизонтальное ребро, G = вертикальное;
                                    плоские фрагменты discard'ятся, таргет очищен в 0)
edges ──smaa_blend.frag──▶ weights (RGBA8; R/G = левый/правый вес, B/A = верх/нижний;
                                    читает LUT AreaTex 160×560 RG8 и SearchTex 64×16 R8)
source + weights ──smaa_neighbor.frag──▶ target (RGBA8) ──blit──▶ swapchain
```

- Алгоритм — **эталонный SMAA 1x** (`shaders/smaa.hlsl`, preset HIGH: порог 0.1,
  16 шагов поиска, диагональное обнаружение, скругление углов 25) через его
  GLSL-ветку (`SMAA_GLSL_4`); шейдеры-обёртки только объявляют ресурсы,
  `SMAA_RT_METRICS` и вызывают pass-функции эталона. Атрибуция и лицензия —
  `shaders/SMAA_LICENSE.txt`.
- **LUT — официальные данные**: `AreaTex` (160×560, 2 канала) и `SearchTex`
  (64×16, 1 канал) из `iryoku/smaa` `Textures/AreaTex.h`/`SearchTex.h`,
  сконвертированы в сырые байты (`shaders/luts/*.bin`, 179 200 + 1 024 Б) и
  вкомпилированы `include_bytes!`; длины проверяются `const`-assert'ом и
  юнит-тестами (`gpu_aa_tests`).
- **Сэмплеры**: point — для лумы (точные тексели) и `SearchTex`; linear — для
  edges/AreaTex (эталон делает билинейные выборки на дробных смещениях −0.25
  текселя) и финального смешивания. Каждому слоту сэмплера соответствует свой
  `Sampler`.
- **Форматы**: промежуточные таргеты — RGBA8 (как эталон, веса 0..1); LUT —
  `R8G8_UNORM`/`R8_UNORM`. Uniform-блок один на все проходы:
  `SmaaParams { vec4 metrics }` (1/w, 1/h, w, h), 16 Б std140.
- **Стоимость** (замер `gpu_aa --bench`, RTX 3080 Ti, release, offscreen+fence):
  цепочка SMAA **0,134 мс** при `S=2` (3 прохода ≈ 0,045 мс) и **0,161 мс** при
  `S=4` (≈ 0,054 мс); FXAA — 0,031/0,038 мс. То есть SMAA дороже FXAA на
  ~0,10 мс, это 0,8 % бюджета 60 Гц и **не роняет fps** (полный отчёт —
  `profiling.md` §«Бенч AA»).
- Настройка: `--aa smaa` / `display.aa` / `Setup → Antialiasing → SMAA`;
  `SdlWindow::aa()` возвращает фактический режим (после fallback — `Off`).
- LUT загружаются **один раз** на устройство (отдельный command buffer при
  первом SMAA-кадре), текстуры edges/weights пересоздаются вместе с кадром.

## Выбор GPU-адаптера

AA-устройство — Vulkan-устройство; SDL 3.5 (вендор) не выставляет перечисление
физических устройств и индекс адаптера, только свойство
`SDL_PROP_GPU_DEVICE_CREATE_PREFERLOWPOWER_BOOLEAN` (класс). Реализовано так:

| Слой | Что делает |
|---|---|
| `max_render::gpu_adapter` (чистый) | `GpuAdapterClass {HighPerformance,LowPower}`, `GpuAdapters` (имена по классам), разбор `display.gpu_adapter` (`auto`/имя/токен класса), правило fallback'а |
| `GpuPresenter::probe_adapters` | создаёт и сразу уничтожает по устройству каждого класса, читает имя (`SDL_PROP_GPU_DEVICE_NAME_STRING`, добавлено в вендор-форк `sdl3`) |
| `SdlWindow` | `probe_gpu_adapters` (кэш на окно), `set_gpu_adapter(class)` → `release_backend()`, т.е. следующее устройство создаётся на выбранном классе |
| `max_app` | `display.gpu_adapter` в jsonc, строка `GPU adapter` в `Setup` (циклическая: `Auto` + имена), `apply_gpu_adapter` + `settings::save_gpu_adapter` |
| `settings.jsonc` | `"gpu_adapter": "auto"` по умолчанию; запись сохраняет комментарии файла |

Когда probe выполняется: **лениво** — при первом открытии диалога `Setup`
(список имён) или на старте, если `display.gpu_adapter` задан **именем**
(имя нужно сопоставить с классом). `auto` и токен класса probe не требуют,
поэтому прогон `aa = Off` (в т.ч. golden 1:1 `S = 1`) **не создаёт GPU-устройств
вовсе** — контракт слоя вывода сохраняется.

Ограничение (документировано): на машине с двумя дискретными GPU второй не
выбирается — SDL 3.5 сам берёт адаптер с большим VRAM; перечислены два класса.
Неизвестное имя в файле — видимый fallback на `high-performance` со строкой в
логе, запуск не падает. На референс-машине probe даёт
`NVIDIA GeForce RTX 3080 Ti` (high-performance) и `Intel(R) UHD Graphics 630`
(low-power); выбор `low-power` действительно создаёт устройство на Intel
(проверено `gpu_aa --adapter low-power --dump` и запуском клиента с
`display.gpu_adapter = "Intel(R) UHD Graphics 630"`: лог
`SDL: GPU-устройство AA создано на адаптере Intel(R) UHD Graphics 630`).

### Почему Vulkan only

Устройство создаётся с `ShaderFormat::SPIRV` (решение владельца), поэтому SDL
выбирает Vulkan-бэкенд; DXIL/MSL потребовали бы второй копии шейдеров и выходят
за рамки этой фазы.

## Спайк (этап 1)

Проверено на вендоре MonadTeq **SDL 3.5.0** (`max-brh-vendor/SDL`, коммит
`c8da179`) с Rust-клиентом `sdl3` 0.22.1 → `sdl3-sys` 0.7.3 (**bindings 3.4.20**):

| Проверка | Результат |
|---|---|
| `SDL_GPU` в сборке вендора | CMakeCache собранного SDL: `SDL_GPU:BOOL=ON`, `SDL_VULKAN:BOOL=ON` |
| Создание устройства «только SPIR-V» | `ShaderFormat(2)` = SPIRV; драйвер Vulkan |
| Claim окна / swapchain | `B8g8r8a8Unorm`, 91 кадр презентован в спайке |
| FXAA-пайплайн из SPIR-V | создан и исполнен (см. гейты) |
| SMAA-пайплайн из SPIR-V (3 прохода + LUT) | создан и исполнен; дамп `--aa smaa` сравнён с `--aa off` попиксельно (2026-11-30) |
| Probe адаптеров (два устройства) | `NVIDIA GeForce RTX 3080 Ti` (high-performance) и `Intel(R) UHD Graphics 630` (low-power); AA работает на обоих (2026-11-30) |
| ABI 3.4.20 ↔ 3.5.0 | **расхождений не обнаружено**: используемые функции GPU API стабильны в 3.x, все вызовы прошли |

Расхождение версий (bindings 3.4.20, библиотека 3.5.0) осознанное и то же, что
для остального клиента (`max-brh-vendor/README.md`): SDL держит ABI внутри
мажорной версии. Если появится отказ конкретного вызова GPU API — эскалация,
синхронизация на `sdl3-sys` 3.5.x отдельной задачей.

## Гейты (DoD)

Автоматические (`cargo nextest run -p max_render -p max_app --no-default-features`,
без GPU/окна):

| Гейт | Где |
|---|---|
| PixelPerfect 1:1 байт-в-байт (aa=Off, S=1) | существующие golden-CRC/QA + `render_tests` |
| `aa=Off` (HD) == текущий HD-кадр | `hd_presentation::the_hd_frame_is_the_current_hd_frame` |
| snapshot/CRC не зависят от aa | `presentation_gate::antialiasing_does_not_change_the_snapshot_or_digest` |
| `AaMode` = off/fxaa/smaa, `2`/`4` — ошибка | `render_scale_tests`, `main_tests`, `settings_tests` |
| клип blit-регионов (letterbox/crop/swapchain меньше кадра) | `gpu_aa_tests` |
| uniform-блок FXAA = 16 байт std140 | `gpu_aa_tests` |
| SMAA: 3 прохода, uniform 16 Б, размеры LUT | `gpu_aa_tests` (`SMAA_PASSES`, `SmaaParams`, `SMAA_*_TEX_*`) |
| SMAA LUT-блобы совпадают с объявленными размерами | `const`-assert в `gpu_present` + `gpu_aa_tests` |
| `S=1` принудительно Off | `settings_tests::pixel_perfect_forces_antialiasing_off` |
| адаптер: имя/класс/fallback | `gpu_adapter_tests` |
| `display.gpu_adapter` в jsonc (разбор) | `settings_tests::the_settings_file_carries_the_gpu_adapter` |
| запись `display.gpu_adapter` сохраняет комментарии файла | `settings_tests::writing_the_gpu_adapter_preserves_the_jsonc_layout` |
| сохранение переживает перезапуск (round-trip) | `settings_tests::the_gpu_adapter_survives_a_round_trip_through_the_file` |
| строка `GPU adapter` в `Setup` (цикл, клик, inert без probe) | `preferences_tests::the_gpu_adapter_row_*` |

Ручной (нужен GPU-девайс; `nextest` headless его не запускает) —
**синтетический тест FXAA/SMAA и перф-бенч**: `crates/max_render/examples/gpu_aa.rs`.

```sh
# интерактивный гейт: F переключает Off → FXAA → SMAA
cargo run -p max_render --features sdl-from-source --example gpu_aa -- --frames 90
# дамп AA-таргета для попиксельного сравнения Off/FXAA/SMAA
cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- \
    --aa smaa --dump smaa.ppm
# стоимость AA при S=2 и S=4 (Off/FXAA/SMAA)
cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- --bench
# выбор адаптера (класс) и проверка, что AA работает на нём
cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- \
    --adapter low-power --aa smaa --dump intel.ppm
```

Кадр `S=2` с жёсткой геометрией (круг, линия 45°, полосы 1 px, плоские блоки,
полоса-прямоугольник); `F` переключает режим на лету. Проверено (дампы
AA-таргета сравнены попиксельно):

- края круга и линии 45° получают промежуточные уровни (FXAA и SMAA работают);
  у SMAA профиль шире и мягче (диагонали, скругление углов);
- плоские участки (интерьер блока, фон) — **байт-в-байт** как при `off`;
- ориентация кадра не инвертируется (viewport SDL3 GPU флипнут: `y=+1` — верх;
  лучшее совмещение дампов `off`/`smaa` — смещение `(0,0)`);
- на другом адаптере (`low-power` = Intel UHD 630) тот же кадр отличается от
  NVIDIA-версии максимум на 1 уровень 8-битного канала (округление сэмплеров),
  т.е. пайплайн не зависит от устройства.

Fallback: при недоступном устройстве/шейдере печатается одна строка
`SDL: GPU-сглаживание недоступно (…) — сглаживание переключено на off` и кадр
идёт через Canvas.

## Производительность

Цель из дизайна: `S=2 + FXAA < 1 мс` на GPU — выполнена с запасом. Замер —
`gpu_aa --bench` (offscreen-цепочка + fence, см. `profiling.md` §«Бенч AA»;
`hd_frame_bench` меряет только CPU-кадр `S` и от `aa` не зависит):

| S | AA-цепочка | один проход | доля бюджета 16,67 мс |
|---|---|---|---|
| 2 | FXAA 0,03 мс / SMAA 0,14 мс | 0,03 / 0,045 мс | 0,2 % / 0,8 % |
| 4 | FXAA 0,03–0,08 мс / SMAA 0,16 мс | 0,03–0,08 / 0,054 мс | 0,2–0,5 % / 1,0 % |

CPU-путь не изменился: кадр `S` и его время те же, что до GPU-AA; сглаживание
ушло с CPU (box-фильтр `S·aa` дороже на порядок). Лимит 200 fps главного цикла
(`FrameLimiter`) на AA не влияет — лимитер стоит после `present`.

## Развилки владельца (решение 2026-11-27)

1. **Заменить SSAA** на GPU-AA (`AaMode → Off/Fxaa/Smaa`).
2. **Чистый разрыв** `--aa` (off|fxaa|smaa; 2|4 — ошибка).
3. **Только Vulkan + SPIR-V**; DXIL позже.
4. **FXAA сейчас**, SMAA — фаза 2 — **закрыта 2026-11-30** (SMAA 1x, 3 прохода +
   LUT, см. выше).
5. **Адаптер AA-устройства выбирается** (2026-11-30): `display.gpu_adapter` +
   строка `GPU adapter` в `Setup`, выбор переживает перезапуск.

## Перегенерация шейдеров

`.spv` коммитятся; сборке GLSL-компилятор не нужен (`build.rs` следит за
`shaders/*`). Пересборка (SMAA-обёртки используют `#include "smaa.hlsl"`,
поэтому нужен `-I` каталога шейдеров):

```sh
glslangValidator -V --target-env vulkan1.0 -o fxaa.vert.spv fxaa.vert
glslangValidator -V --target-env vulkan1.0 -o fxaa.frag.spv fxaa.frag

# SMAA: один вершинный шейдер и три прохода
glslangValidator -V --target-env vulkan1.0 -I. -o smaa.vert.spv smaa.vert
glslangValidator -V --target-env vulkan1.0 -I. -o smaa_edge.frag.spv smaa_edge.frag
glslangValidator -V --target-env vulkan1.0 -I. -o smaa_blend.frag.spv smaa_blend.frag
glslangValidator -V --target-env vulkan1.0 -I. -o smaa_neighbor.frag.spv smaa_neighbor.frag
```

SMAA-исходники: `smaa.hlsl` — эталонная реализация SMAA 1x (ветка `SMAA_GLSL_4`),
`SMAA_LICENSE.txt` — её лицензия (MIT-подобная, с атрибуцией). LUT
`shaders/luts/area_tex.bin` (160×560 RG8) и `search_tex.bin` (64×16 R8) — сырые
байты из официальных `Textures/AreaTex.h`/`SearchTex.h` (`iryoku/smaa`);
пересобрать: `python -c` разбор hex-массивов (см. `shaders/README.md`).

SPIR-V 1.0 (проверяется `words[1] == 0x00010000`) — минимум для Vulkan 1.0.
