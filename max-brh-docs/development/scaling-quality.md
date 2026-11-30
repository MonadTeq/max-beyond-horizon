# Размытие при масштабировании — анализ и план

Версия 0.2 (Графический программист / Разработчик) · 2026-11-30.
(0.1 — 2026-11-28: исключение upscale-linear и PixelArt.)

> **v0.2 — адаптивный S и линейный даунскейл.** Решение владельца
> 2026-11-30 (`adaptive-scale.md`) добавило второй случай фильтрации:
> когда рендер-кадр **больше** контент-области окна (`k < 1`, адаптивный
> суперсэмплинг), финальный blit идёт **линейно** — иначе прореживание
> суперсэмпла nearest-ом даёт алиасинг. Это не отменяет решение 0.1:
> upscale-linear при `k >= 1` по-прежнему исключён, политика `Nearest`
> (pixel-perfect) / `PixelArt` (HD) не изменилась.

## Где возникает мыло (единственная точка)

**Финальный blit окна.** В v0.1 здесь был билинейный `Linear` в Hd: при любом
`k ≠ 1` весь готовый кадр растягивался (`sdl_window.rs present_canvas`,
`gpu_present.rs` blit). Политика 0.1 это убрала: при `k >= 1` blit nearest
(PixelArt в HD), поэтому 1920×1080 (S=2, k=1.125), 1920×1440 (k=1.5) и ручной
ресайз не мылят. v0.2 оставляет за блитом ровно один линейный случай —
**даунскейл** `k < 1` (адаптивный S), где линейная фильтрация и есть
суперсэмплинг.

**НЕ мыло:** сэмплинг тайлов (`render_tile_into`/`render_tile_cpp_into` — nearest), спрайты (`scale_pixels = v·zoom/64` — nearest), HD-слои (nearest на CPU) — всё бит-в-бит с оракулом, менять нельзя. Зерно при отдалении (zoom-out) — это отбрасывание текселей, не мыло.

## PIXELART в вендоре

- SDL 3.5.0: `SDL_SCALEMODE_PIXELART` есть (с 3.4.0), все бэкенды.
- sdl3-sys 0.7.3: биндинг есть.
- **sdl3 0.22.1: варианта нет** — сделан vendor-патч крейта:
  `max-brh-vendor/sdl3-fork` (enum + `From`/`TryFrom`, по образцу
  `sdl3-src-fork`; подключён через `[patch.crates-io]`).
- GPU API: PIXELART нет (только Nearest/Linear) — эмуляция шейдером = фаза 2;
  поэтому FXAA-путь блитит Nearest при `k >= 1` и Linear при `k < 1` (v0.2).

## Новая политика (рекомендация)

1. **Linear исключить из АПСКЕЙЛА**: все ассеты — пиксель-арт; при `k >= 1`
   linear бесполезен при 1:1 и вреден при растяжении; «мягкость» даёт FXAA до
   блита. **Исключение v0.2** — даунскейл `k < 1` (см. ниже): там linear —
   это суперсэмплинг, а не растяжение.
2. Canvas: Hd → **PixelArt** (ровнее при дробных k), PixelPerfect → **Nearest**;
   защита от SDL < 3.4 (fallback Nearest).
3. GPU (FXAA): blit → **Nearest** при `k >= 1`; **Linear** при `k < 1`
   (v0.2).
4. CPU-сэмплеры не трогать.

## Развилки владельца (решение 2026-11-28)

1. **Linear исключён полностью** (остаются Nearest/PixelArt).
2. HD Canvas — **PixelArt** (vendor-патч sdl3).
3. PixelPerfect — **Nearest** (как сейчас).

## Развилки владельца (решение 2026-11-30)

4. **Даунскейл `k < 1` поддержан** (адаптивный S, `adaptive-scale.md`), и его
   blit — **Linear**: суперсэмплинг обязан фильтроваться. Это уточнение
   пункта 1: исключён **upscale**-linear, а не линейное сжатие.

## Этапы (Разработчик)

1. `FilterMode {Nearest, PixelArt}` + `filter()` (Linear удалить). *v0.2
   возвращает `Linear` только для даунскейла (этап 5).*
2. Canvas-маппинг + vendor-патч sdl3 + fallback SDL<3.4.
3. GPU-blit Nearest.
4. Гейты: PixelPerfect байт-в-байт; HD без мыла при зуме; нецелые k (1366×768, 1920×1080+FXAA) — резкость, неровность блоков ≤1 px допустима.
5. (v0.2) Адаптивный S (`adaptive-scale.md`) + `Linear` при `k < 1`:
   Canvas `ScaleMode::Linear`, GPU `Filter::Linear`; `k >= 1` — политика 1–3.

## Реализация (2026-11-28)

Политика внедрена. Презентация only: симуляция, `snapshot_bytes`/`state_digest`
и golden 1:1 не меняются.

| Этап | Что сделано | Где |
|---|---|---|
| 1 | `FilterMode { Nearest, PixelArt }`, `Linear` удалён; `RenderScale::filter()` → PixelPerfect: `Nearest`, Hd2/Hd4: `PixelArt`; `FilterMode::ALL`/`label()`; unit-тесты полного маппинга и границы SDL 3.4 | `max-brh/crates/max_render/src/render_scale.rs`, `render_scale_tests.rs` |
| 2 | Vendor-патч `sdl3` 0.22.1: `ScaleMode::PixelArt` + `From`/`TryFrom` (единственный diff); подключение `[patch.crates-io] sdl3 = "../max-brh-vendor/sdl3-fork"` | `max-brh-vendor/sdl3-fork/` (`src/sdl3/render.rs`, `FORK.md`), `max-brh/Cargo.toml` |
| 3 | Canvas: `FilterMode` → `ScaleMode` в `present_canvas`, рантайм-guard «SDL ≥ 3.4, иначе Nearest + строка в лог (одна на процесс)»; GPU-FXAA: blit в swapchain всегда `Filter::Nearest` | `max_render/src/sdl_window.rs`, `gpu_present.rs` |
| 4 | Доки: guardrail 5, колонка «Фильтр» таблицы разрешений, статус реализации | `remaster-hd.md`, `window-resolutions.md`, `scaling-quality.md` |
| 5 (v0.2) | Даунскейл `k < 1`: `FilterMode::Linear` + `FilterMode::for_presentation(render_scale, downscales)`; Canvas → `ScaleMode::Linear`, GPU-blit → `Filter::Linear`; `ScreenGeometry::downscales()`; при `k >= 1` — прежняя политика | `max_render/src/render_scale.rs`, `sdl_window.rs`, `gpu_present.rs`, `presentation.rs`; `max_app/src/main.rs` (адаптивный S) |

### Гейты

- **PixelPerfect 1:1** — байт-в-байт: путь по-прежнему nearest, `Linear` в него
  не попадал; golden-кадры (`max-brh-qa/golden/`) не перегенерируются.
- **HD при целых k** (`1280×960`, `1920×1440`) — `PixelArt` == `Nearest`:
  блоки `S×S` целые, кадр идентичен историческому nearest-апскейлу.
- **HD при дробном k** (`1920×1080`, k=1.125; `1366×768`) — ровные блоки без
  билинейного мыла; неровность блоков ≤ 1 px допустима.
- **FXAA** — сглаживание только до апскейла, блит в `content_rect` всегда
  nearest при `k >= 1`: двойной фильтрации (FXAA + linear) больше нет.
- **Даунскейл `k < 1` (v0.2)** — кадр рисуется крупнее контент-области и
  уменьшается **линейно**: алиасинга прореживания нет, картинка чётче
  растянутой. При `k >= 1` фильтр не меняется, поэтому этот гейт не влияет на
  pixel-perfect и HD-апскейл.
- **Детерминизм** — фильтр живёт в слое вывода, `presentation_gate` и
  `state_digest` от него не зависят.
- **Откат** — SDL < 3.4 (system-SDL3/`sdl-vcpkg`) даёт `Nearest` с логом, окно
  не падает и игра не меняется.
