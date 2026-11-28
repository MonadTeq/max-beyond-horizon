# Размытие при масштабировании — анализ и план

Версия 0.1 (Графический программист) · 2026-11-28.

## Где возникает мыло (единственная точка)

**Финальный blit окна.** `RenderScale::filter()` = Linear в Hd → при любом k≠1 весь готовый кадр растягивается билинейно (`sdl_window.rs present_canvas`, `gpu_present.rs` blit). k≠1 — штатный случай: 1920×1080 (S=2, k=1.125), 1920×1440 (k=1.5), любой ручной ресайз окна.

**НЕ мыло:** сэмплинг тайлов (`render_tile_into`/`render_tile_cpp_into` — nearest), спрайты (`scale_pixels = v·zoom/64` — nearest), HD-слои (nearest на CPU) — всё бит-в-бит с оракулом, менять нельзя. Зерно при отдалении (zoom-out) — это отбрасывание текселей, не мыло.

## PIXELART в вендоре

- SDL 3.5.0: `SDL_SCALEMODE_PIXELART` есть (с 3.4.0), все бэкенды.
- sdl3-sys 0.7.3: биндинг есть.
- **sdl3 0.22.1: варианта нет** — сделан vendor-патч крейта:
  `max-brh-vendor/sdl3-fork` (enum + `From`/`TryFrom`, по образцу
  `sdl3-src-fork`; подключён через `[patch.crates-io]`).
- GPU API: PIXELART нет (только Nearest/Linear) — эмуляция шейдером = фаза 2;
  поэтому FXAA-путь блитит всегда Nearest.

## Новая политика (рекомендация)

1. **Linear исключить полностью** из презентации: все ассеты — пиксель-арт; при k=1 linear бесполезен, при k≠1 — вреден; «мягкость» даёт FXAA до блита.
2. Canvas: Hd → **PixelArt** (ровнее при дробных k), PixelPerfect → **Nearest**; защита от SDL < 3.4 (fallback Nearest).
3. GPU (FXAA): blit → **Nearest** всегда.
4. CPU-сэмплеры не трогать.

## Развилки владельца (решение 2026-11-28)

1. **Linear исключён полностью** (остаются Nearest/PixelArt).
2. HD Canvas — **PixelArt** (vendor-патч sdl3).
3. PixelPerfect — **Nearest** (как сейчас).

## Этапы (Разработчик)

1. `FilterMode {Nearest, PixelArt}` + `filter()` (Linear удалить).
2. Canvas-маппинг + vendor-патч sdl3 + fallback SDL<3.4.
3. GPU-blit Nearest.
4. Гейты: PixelPerfect байт-в-байт; HD без мыла при зуме; нецелые k (1366×768, 1920×1080+FXAA) — резкость, неровность блоков ≤1 px допустима.

## Реализация (2026-11-28)

Политика внедрена. Презентация only: симуляция, `snapshot_bytes`/`state_digest`
и golden 1:1 не меняются.

| Этап | Что сделано | Где |
|---|---|---|
| 1 | `FilterMode { Nearest, PixelArt }`, `Linear` удалён; `RenderScale::filter()` → PixelPerfect: `Nearest`, Hd2/Hd4: `PixelArt`; `FilterMode::ALL`/`label()`; unit-тесты полного маппинга и границы SDL 3.4 | `max-brh/crates/max_render/src/render_scale.rs`, `render_scale_tests.rs` |
| 2 | Vendor-патч `sdl3` 0.22.1: `ScaleMode::PixelArt` + `From`/`TryFrom` (единственный diff); подключение `[patch.crates-io] sdl3 = "../max-brh-vendor/sdl3-fork"` | `max-brh-vendor/sdl3-fork/` (`src/sdl3/render.rs`, `FORK.md`), `max-brh/Cargo.toml` |
| 3 | Canvas: `FilterMode` → `ScaleMode` в `present_canvas`, рантайм-guard «SDL ≥ 3.4, иначе Nearest + строка в лог (одна на процесс)»; GPU-FXAA: blit в swapchain всегда `Filter::Nearest` | `max_render/src/sdl_window.rs`, `gpu_present.rs` |
| 4 | Доки: guardrail 5, колонка «Фильтр» таблицы разрешений, статус реализации | `remaster-hd.md`, `window-resolutions.md`, `scaling-quality.md` |

### Гейты

- **PixelPerfect 1:1** — байт-в-байт: путь по-прежнему nearest, `Linear` в него
  не попадал; golden-кадры (`max-brh-qa/golden/`) не перегенерируются.
- **HD при целых k** (`1280×960`, `1920×1440`) — `PixelArt` == `Nearest`:
  блоки `S×S` целые, кадр идентичен историческому nearest-апскейлу.
- **HD при дробном k** (`1920×1080`, k=1.125; `1366×768`) — ровные блоки без
  билинейного мыла; неровность блоков ≤ 1 px допустима.
- **FXAA** — сглаживание только до апскейла, блит в `content_rect` всегда
  nearest: двойной фильтрации (FXAA + linear) больше нет.
- **Детерминизм** — фильтр живёт в слое вывода, `presentation_gate` и
  `state_digest` от него не зависят.
- **Откат** — SDL < 3.4 (system-SDL3/`sdl-vcpkg`) даёт `Nearest` с логом, окно
  не падает и игра не меняется.
