# Стандартные разрешения окна — план

Версия 0.1 (дизайн Графического программиста) · 2026-11-28. Реализует Разработчик.

## Модель

Целевое разрешение = размер ОКНА в точках (не рендер-кадра). Логический кадр 640×480 навсегда; рендер-кадр 640·S × 480·S; окно открывается точно W×H; кадр вписывается дробным масштабом (4:3). Для 16:9 — чёрные поля слева/справа (letterbox/pillarbox). Рендер-S явной цели: правило «наибольший S∈{1,2,4} с fit≥1». Запуск без явной цели — авто-режим с собственным правилом (`adaptive-scale.md`).

## Таблица (9 целей)

| Цель | S | k | Контент | Поля | Фильтр | AA |
|---|---|---|---|---|---|---|
| 640×480 | 1 | 1.0 | 640×480 | — | nearest | Off |
| 800×600 | 1 | 1.25 | 800×600 | — | nearest | Off |
| 1024×768 | 1 | 1.6 | 1024×768 | — | nearest | Off |
| 1280×960 | 2 | 1.0 | 1280×960 | — | pixelart | Off/FXAA |
| 1280×720 | 1 | 1.5 | 960×720 | бока 160 | nearest | Off |
| 1366×768 | 1 | 1.6 | 1024×768 | бока 171 | nearest | Off |
| 1600×900 | 1 | 1.875 | 1200×900 | бока 200 | nearest | Off |
| 1920×1080 | 2 | 1.125 | 1440×1080 | бока 240 | pixelart | Off/FXAA |
| 1920×1440 | 2 | 1.5 | 1920×1440 | — | pixelart | Off/FXAA |

## Ключевые решения

1. `FractionalFrameScale` (новая, точная целочисленная) рядом с `FrameScale` (не менять): fit/offset/content_rect/window_to_frame; инвариант равенства с FrameScale на целых случаях (гарант golden 1:1).
2. `ScreenGeometry.fit` — дробная раскладка; легаси-аксессоры остаются.
3. `TargetResolution` (enum 9 + legacy 2560×1920): width/height/render_scale/is_wide/parse.
4. Фильтр — по режиму: **nearest** в PixelPerfect (S=1), **pixelart** в Hd
   (SDL ≥ 3.4, иначе nearest с логом; решение владельца 2026-11-28,
   `scaling-quality.md`), linear для апскейла не используется; при даунскейле
   `k < 1` blit **линейный** (v0.2, `adaptive-scale.md`). FXAA — в рендер-кадре,
   blit в content_rect: у Canvas фильтр режима, у GPU-пути nearest при `k >= 1`
   и linear при `k < 1`.
5. Параметр: `--resolution WxH` (9 значений), `settings.jsonc display.resolution` (семантика: целевой размер окна), Setup — 9 позиций. Приоритет CLI > jsonc > дефолт. Конфликты (--resolution+--scale, +--hd-scale несовпадение S, display.scale↔resolution) — видимые ошибки.
6. **Дефолт запуска без флагов (2026-11-30) — HD ×2.** `settings::DEFAULT_RENDER_SCALE = RenderScale::Hd2`, `VideoChoice::default()` — `1280×960` (точный ×2-кадр, `k = 1`, без полей), окно — авто-подгонка под рабочий стол (прежнее правило). В шаблоне `settings.jsonc` `display.scale` **закомментирован**: запуск без презентационных переключателей — авто-режим (`adaptive-scale.md`), где `S` следует за окном; `DEFAULT_RENDER_SCALE` — стартовый множитель до измерения окна. Pixel-perfect остаётся явным (`--hd-scale 1`, `--resolution 640x480`, `display.scale = 1`) и байт-в-байт эталоном golden 1:1; QA-драйвер задаёт `S = 1` явно. Устаревший `--scale N` (`N>0`) не меняется: это pixel-perfect окно `640·N × 480·N` (S=1), `--scale 0` — авто при текущем S.

## Этапы (Разработчик)

E0: window_resolution.rs + FractionalFrameScale + ScreenGeometry (чистый max_render) → E1: SDL-конструкторы → E2: settings/CLI/приоритеты → E3: Setup-диалог (9 позиций) → E4: гейты + доки.

## Гейты

A: таблица == правило; равенство с FrameScale; геометрия 9 целей (round-trip, поля → None); 640×480 байт-в-байт; парсинг/ошибки; приоритет/конфликты; цикл диалога. B: интеграционные (окно W×H, SetVideo). C: golden 1:1 не меняется. D: FXAA blit-тесты. E: ручной (9 разрешений + 150% DPI).

## Развилки владельца (решение 2026-11-28)

1. Legacy «2560x1920» — **скрытый alias** (S=4).
2. Setup-диалог — **циклическая ячейка**.
3. Downscale k<1 — **не поддержан** (отдельная фаза). *Отменено 2026-11-30:
   поддержан как адаптивный суперсэмплинг, см. `adaptive-scale.md`.*
4. DPI≠100% — **дробный fill** (без полей).
5. Термин «letterbox» сохранён (боковые поля 16:9).

## Авто-режим: адаптивный S (решение 2026-11-30)

Правило таблицы выше действует только для **явно выбранной** цели
(`--resolution`/`display.resolution`/Setup): цель задаёт точный размер окна и
`S`, и это осознанный выбор пользователя. Запуск **без** презентационных
переключателей (`--resolution`, `--hd`, `--hd-scale`, `--scale N`,
`display.scale`, `display.resolution`, `window.scale`, выбор Setup) — это
**АВТО-режим**: окно выбирает наибольший `S ∈ {1,2}`, у которого рендер-кадр
покрывает контент-область окна при `k <= 1` (1:1 или даунскейл), с защитой от
перерасхода «меньше 2× контента по каждой оси». Авто-S ограничен `×2`
(CPU-кадр `×4` ~67 мс/15 fps); окно крупнее кадра `×2` растягивает его, а
`S = 4` остаётся явным выбором (`--hd-scale 4`, `display.scale: 4`). Правило
пересчитывается на ресайзе и входе/выходе из полного экрана, HD-слои
перезагружаются. Полное описание — `adaptive-scale.md`. Для стандартных целей
ответы правила совпадают с таблицей при 4:3 (`1024×768` → S=2 в авто, `S=1` в
таблице — разница осознанная: авто предпочитает суперсэмплинг, явная цель —
исторический 1:1).

## Реализация (2026-11-28)

Этапы E0–E4 выполнены; 1:1-эталон игрового кадра не меняется.

| Этап | Что сделано | Где |
|---|---|---|
| E0 | `TargetResolution` (9 + legacy): `width`/`height`/`render_scale`/`is_wide`/`parse`; `FractionalFrameScale` (`fit`/`offset`/`content_rect`/`window_to_frame`/`frame_to_window`, точная целочисленная); `ScreenGeometry::fit` — дробная раскладка, легаси-аксессоры сохранены | `max-brh/crates/max_render/src/window_resolution.rs`, `frame_scale.rs`, `presentation.rs` |
| E0 тесты | A1: таблица == правило «max S с fit≥1»; A2: равенство с `FrameScale` на целых; A3: геометрия 9 целей (round-trip, поля → `None`); A4: 640×480 — тождество | `window_resolution_tests.rs`, `frame_scale_tests.rs`, `presentation_tests.rs` |
| E1 | `SdlWindow::new_with_resolution` / `reopen_with_resolution` (окно ровно W×H точек, `S` из цели; общий помощник с `reopen_with_render_scale`) | `max_render/src/sdl_window.rs` |
| E2 | `--resolution WxH`; `settings.jsonc display.resolution` — целевой размер окна; приоритет CLI > jsonc > дефолт; конфликты (`--resolution`+`--scale`, несовпадение S с `--hd-scale`, `display.scale`↔`resolution`, `display.resolution`+`window.scale`) — видимые ошибки; `WindowPresentation::apply_video` | `max_app/src/main.rs`, `settings.rs` |
| E3 | `Setup → Resolution` — циклическая ячейка по 9 (клик/Space/Left-Right, caption `WxH`); хинты letterbox и S=1-AA; зеркала QA (`ui.rs`, `qa/runner.rs`, `qa_driver.rs`) | `max_app/src/preferences.rs`, `ui.rs` |
| E4 | `presentation_gate` — 9 профилей (snapshot/digest == 1:1); `window_presentation` — окно WxH, `SetVideo` не трогает партию; FXAA blit-тесты (масштабирование fractional-источника в `content_rect`) | `max_app/tests/presentation_gate.rs`, `window_presentation.rs`; `max_render::gpu_aa` |
| E5 (2026-11-30) | Авто-режим: `adaptive_scale` (правило), `PresentationSettings::auto_scale`, `WindowPresentation::sync_auto_scale` на ресайзе/fullscreen; даунскейл `k < 1` в `FractionalFrameScale` (без кропа); фильтр `FilterMode::Linear` при `k < 1` (Canvas `ScaleMode::Linear`, GPU `Filter::Linear`) | `max_render/src/adaptive_scale.rs`, `frame_scale.rs`, `presentation.rs`, `render_scale.rs`, `sdl_window.rs`, `gpu_present.rs`; `max_app/src/settings.rs`, `main.rs` |

Гейты по DoD: 640×480 байт-в-байт (A4 + `upscale_does_not_touch_the_source_frame`
+ golden 1:1); каждая из 9 целей — корректное окно/`content_rect`/letterbox;
клики в полях → `None`; детерминизм (`presentation_gate`); FXAA совместим с
дробным blit. Авто-режим: примеры правила (`1024×768` → S=2, `1280×960` → S=2,
fullscreen `1920×1080` → S=2, `2560×1440` → S=2, `640×480` → S=1; `S = 4`
автоматически не выбирается), round-trip геометрии при `k < 1`, линейный
фильтр даунскейла, VRAM при явном S=4 в квоте, fps авто-режима ~53 при S=2.
