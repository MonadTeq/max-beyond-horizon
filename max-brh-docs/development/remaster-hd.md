# План ремастера под высокое разрешение (HD)

Версия 0.1 (проект Архитектора) · 2026-11-26. Отдельный трек.

## Ключевой принцип

**HD — только презентация.** Симуляция (`max_core`), сетевая модель, `snapshot_bytes`/
`state_digest`/CRC и golden-наборы 1:1 **не меняются ни на байт**. Ремастер —
опциональный слой подмены текстур поверх 1:1-рендера, по-ассетный fallback.
С 2026-11-30 **режим по умолчанию — HD ×2** (`S = 2`, кадр `1280×960`): свежая
установка не пикселизуется на большом окне/полном экране. Pixel-perfect `S = 1`
остаётся байт-в-байт эталоном и включается явно (`--hd-scale 1`, `--resolution
640x480`, `display.scale = 1`).

## Итог оценки

- Рендер уже разделён на чистый слой (`max_render`) + SDL-слой (`sdl_window`), презентация
  отделена от детерминизма (`presentation_gate`). Готовая точка встраивания HD без касания ядра.
- **Главный барьер — палитровая модель**: спрайты/тайлы/UI — индексы палитры; командные
  цвета (`ColorLut`), яркость (`BrightnessLut`) и циклы (`ColorCycles`) применяются в момент
  отрисовки к индексу. KTX2/Basis — RGBA, поэтому прямое «запекание» ломает реколор.
- **Второй барьер — бэкенд**: `SdlWindow::present` — SDL3 `Canvas` (2D, RGBA32), не грузит
  BC7/ASTC. Двухфазно: транскод KTX2→RGBA8 на CPU, затем (опц.) сырой GPU.

## Режимы презентации (`RenderScale`)

- `S=1` → **PixelPerfect** (сегодняшний 1:1), байт-в-байт неизменен.
- `S∈{2,4}` → **Hd**: логический кадр `640·S × 480·S`, HD-текстуры;
  сэмплирование тайлов — nearest (как в оракуле), финальный blit — `PixelArt`
  (ровные блоки при дробном k). Координаты UI/клики/камера/симуляция остаются в
  640×480 (тот же паттерн `ScreenGeometry`, ещё одно звено
  `window→render→/S→logical`).

## Развилки (решение владельца 2026-11-26)

1. **Модель реколора**: **индекс-доменный HD + палитровая LUT на GPU** (командные слоты
   32–39/48–63 сохраняют семантику, `ColorLut`/`BrightnessLut`/циклы = перезапись LUT).
   Запечённые варианты — запасной путь, не основной.
2. **GPU-бэкенд**: **SDL3 Canvas + транскод KTX2→RGBA8 сейчас**, сырой GPU (wgpu/glow)
   — отдельной фазой после R7.
3. **Кратность**: **×2 и ×4**; дефолтный `S` и VRAM-квота — по измерениям R0.

## Ассет-пайплайн

`lossless → basisu (pin, одна CI-машина) → .ktx2 + манифест(content-hash) → target/remaster/
→ run-time транскодер pure-Rust → подмена в sdl_window → fallback на MAX.RES`.

Маппинг: тайлы `.WRL` (без team → RGBA; тайлы циклических слотов 96–127 — RGBA +
индекс-карта для анимации), спрайты юнитов (system+team+brightness+cycles),
хром UI, меню/кнопки, маркеры, курсоры, шрифты. Fallback — `resolve(tag) -> Option<...>`,
отсутствие HD-ассета не ломает запуск.

Тайлы карты (R3): манифест-тег `terrain_tile_<WORLD>_<ID:03>_x<S>` (например,
`terrain_tile_GREEN_1_000_x2`); один тег — одна предзапечённая RGBA-текстура,
`scale` записи совпадает с `S`, тег строится `max_assets::remaster::terrain_tile_tag`.
Сэмплинг — та же формула `Gfx_DecodeMapTile`/`render_tile_into`, но от размера
HD-текстуры. Нет записи в манифесте, файла или декода — тайл рисуется из `.WRL`
(fallback по-ассетный); `S=1` идёт прежним путём и в этот слой не заходит.

Слой террейна **следует за загруженной картой**. Тег несёт имя ресурса планеты,
а идентификаторы тайлов берутся из её `.WRL`; сама карта — данные матча, поэтому
загрузка V70 (кампания 1 — `SAVE1.CAM`) подменяет планету через
`install_save_planet` (`saveload.cpp:796`). После подмены атлас пере-резолвится:
`HdPresenter::sync_terrain` (вызывается из `App::render_frame_hd`, когда меняются
`Assets::world_name`/число тайлов) строит теги той же карты, что рисует 1:1. Без
этого `S=2` рисовал бы тайлы стартовой планеты (`SNOW_1`) идентификаторами
планеты миссии (`GREEN_5`) — каждая клетка показывала бы чужой тайл.
Презентеры, собранные `with_layers`, не пере-резолвятся: у них нет remaster-root.

**Исключение R3 — вода.** Палитра `.WRL` запечена в RGBA **кроме циклических
слотов 96–127**: `World::UpdateColorAnimations` вращает их каждые 100–166 мс, и
вода в оригинале анимируется. Поэтому `HdTile` тайла, чьи исходные пиксели
попадают в любой диапазон `COLOR_CYCLES` (96–127 — вода, 9–31 — маяки/индикаторы
зданий), дополнительно хранит **индекс-карту HD-текселей** (1 B на тексель,
`HdTile::index_bytes`). `HdTerrainAtlas::render_into_with_palette` /
`render_tile_into*_with_palette` перекрашивают эти тексели из 8-битного снимка
палитры (`App::terrain_palette`, `rotate_palette_rgba`); статические тайлы
рисуются предзапечёнными пикселями без накладных расходов. `dt = 0` (QA/golden)
снимка не даёт — HD-кадр байт-в-байт прежний. Индекс-карты входят в VRAM-квоту
(см. `r0-measurements.md` §2.1).

Спрайты юнитов (R4, развилка 1 — индекс-доменный HD): `.ktx2` несёт не картинку,
а **карту индексов** палитры высокого разрешения — `R` = индекс палитры (у тени —
уровень маски затемнения), `A` = покрытие тексела (`0` — прозрачность, `255` —
непрозрачность), `G`/`B` не используются; полезная нагрузка кодируется **без
потерь** (UASTC/без сжатия) — lossy ETC1S сдвинул бы индексы и, значит, цвета.
Решение владельца 2026-11-29: **×2-спрайты индексов не поставляются** — блок
UASTC 4×4 на ×2 покрывает четыре исходных текселя, квантованные эндпоинты не
представляют все четыре индекса, и `R` дрейфует. Манифест помечает
`unit_sprite_*_x2` как allowlisted gap (`gaps[]`), а клиент рисует исходный кадр
через по-ассетный fallback (×1 + `SpriteRenderer` с тем же `zoom` — это ровно
×2-nearest identity). ×2-тени поставляются: маска бинарная, UASTC точен.
Теги: `unit_sprite_<RES>_<FRAME:03>_x<S>` и `unit_shadow_<RES>_<FRAME:03>_x<S>`
(`max_assets::remaster::sprite_frame_tag`/`sprite_shadow_tag`). Реколор —
на CPU: `palette[brightness[team[index]]]` (`IndexPaletteLut`, 256 записей
`Rgba`), циклизация — сначала `rotate_palette`/`ColorCycles`, затем та же LUT,
то есть ровно семантика `SpriteRenderer::color_for` (командные слоты, уровни
0..7, маяки/дрель). Перекрашенный RGBA8 кэшируется по
`(спрайт, кадр, команда, яркость, кадр циклов)`, кэш ограничен и вытесняет
самую старую запись. Геометрия: `zoom` — пиксели рендер-кадра на тайл из 64
текселей; кадр HD занимает `L·zoom/(64·S)` пикселей, хот-спот масштабируется
пропорционально разрешению ассета (`×S` для корректного ассета). Тень — маска:
уровень `0..255` смешивает `Rgba::darken(5)`, так что `255` — ровно исходное
затемнение. Силуэт (`zoom_level < 8`, `Gfx_TeamColorIndexBase`) рисуется по
покрытию карты индексов без обращения к палитре. Fallback — по-ассетный: кадр
без HD-ассета рисует `SpriteRenderer` с тем же `zoom`, что даёт `×S`-апскейл
исходной картинки 1:1; `S=1` в слой R4 не заходит (байт-в-байт прежний кадр).
Модуль: `max_render::hd_sprites` (`HdSpriteBank`, `HdSpriteRenderer`,
`HdSpriteCache`, `HdIndexMap`/`HdIndexFrame`/`HdShadowFrame`, `IndexPaletteLut`).

Хром UI (R5): `FRAMEPIC` (640×480, собственная палитра), `PANELTOP`/`PANELBTM`,
кнопки/меню/поля/списки — картинки `MAX.RES`; командные цвета, яркость и циклы к
ним не применяются, поэтому HD-ассет — предзапечённый RGBA8, один на картинку.
Теги: `chrome_<RES>_x<S>` (`chrome_FRAMEPIC_x2`, `chrome_PANELTOP_x4`,
`chrome_ENDTRN_U_x2` — имя ресурса `MAX.RES` дословно; так же адресуются кнопки
и фоны меню) и `ui_<SLOT>_x<S>` (`ui_button_x2`, `ui_button_hover_x2`,
`ui_panel_x2`, …) для процедурных рамок `max_render::ui`; строители —
`max_assets::remaster::chrome_image_tag`/`ui_skin_tag`. Альфа — прозрачность
исходной картинки: индекс прозрачности `SimpleImage` запекается как `A = 0`,
такие тексели не пишутся, поэтому кнопка/панель компонуется поверх хрома.
Раскладка — константы `max_render::layout` (640×480); `S` входит только на
выводе (`HdChrome::render_rect`/`scaled_rect`), а hit-test и клики остаются в
логических координатах (цепочка `ScreenGeometry::window_to_frame` делит на `S`).
Fallback по-ассетный: `draw_frame`/`draw_panel`/`draw_image` возвращают `None`,
и вызывающий рисует исходную палитровую картинку; вариант
`draw_*_with_fallback` делает это сам по `ChromeSource` — исходным
`BigImage`/`SimpleImage` из `MAX.RES` поверх оконной палитры `FRAMEPIC` (на
`S=1` — байт-в-байт картинка `max_app::chrome`/`panels`, на `S>1` — её
nearest-апскейл `×S`). Слот `UiBox` без HD-скина рисуется процедурно темой
(hover/disabled откатываются на базовый `ui_button`, чтобы одна текстура
держала кнопки HD). `S=1` (`RenderScale::PixelPerfect`) в слой не заходит:
`load` ничего не грузит, а рендер байт-в-байт прежний.
Модуль: `max_render::hd_chrome` (`HdChrome`, `ChromeSource`, `HdImage`,
`HdUiSkin`, `ChromePanel`, `stretch_into`); точка подмены UI-рамок —
`max_render::ui::render_ui_with_skin` (`UiBox`, `UiBoxPainter`).
Все **536** интерфейсных картинок `MAX.RES` (497 `SimpleImage`, 39 `BigImage`,
включая три хром-картинки) идут в банк под теми же тегами и резолвятся лениво
модулем `max_render::hd_ui`: позиция подмены — примитивы панелей/меню
(`Panels::blit`, `menu::blit_simple`, `menu::draw_big_image`), которые пишут
1:1-слой; `HdUiBank` рисует HD-текстуру по `chrome_<RES>_x<S>` и восстанавливает
пиксели, нарисованные поверх картинки, из этого слоя. Кэш ограничен (12 МиБ ×2 /
32 МиБ ×4), поэтому в VRAM одновременно живут только картинки текущего экрана,
а не весь банк.

Шрифты (R6): текст игры рисуется **растровыми** GNW-шрифтами `FONT1.FON`/
`FONT2.FON`/`FONT5.FON`, и ремастер оставляет их растровыми (TTF не
используется): только так сохраняются пиксельный облик, метрики и рельеф
`Text_TextLine`. HD-ассет — один предзапечённый RGBA8-атлас на шрифт и масштаб,
тег `font_<FONT>_x<S>` (`font_FONT1_x2`; `<FONT>` — стем исходного файла,
`FONT1`/`FONT2`/`FONT5`), строитель — `max_assets::remaster::font_tag`.
Раскладка атласа выводится из метрик `.FON`: глифы `0…255` подряд в одну строку,
ячейка `advance·S × height·S`, смещение — префиксная сумма `advance·S`; `A` —
покрытие («чернила» при `A ≥ 128`), `R`/`G`/`B` не используются, поэтому один
атлас обслуживает любой цвет текста, обводку и тень; кодировать без потерь
(UASTC), паддинг текстуры до кратности 4 справа/снизу допустим. Метрики в
рендер-пикселях кадра `640·S × 480·S` масштабируются **точно на S**: `advance`,
высота ячейки, межстрочный интервал `(height+1)·S` и ширина строки
(`Text_GetWidth`); логическая раскладка остаётся 640×480 (`render_point`).
Рельеф сохранён: `Text_TextLine` — заливка, затем сдвиг вниз-вправо на `S`
рендер-пикселей (обводка на диагонали штриха, тень снаружи), запас `+S` вместо
`+1`; `Text_Blit` с `GNW_TEXT_OUTLINE` — копия со сдвигом `S`. Следствие: если
HD-атлас — точный nearest-апскейл исходного битмапа, HD-текст байт-в-байт равен
`×S`-апскейлу 1:1-текста (golden-инвариант R6). Fallback по-шрифтовый: нет тега,
файла, декода, альфа-канала или размеры атласа меньше метрик (в т.ч. ×1-атлас при
`S > 1`) — рисуется исходный GNW nearest-апскейлом `×S`; 8×8-служебный шрифт —
`draw_text_line_hd`. `S=1` в слой не заходит: `load` ничего не резолвит, а
рендер байт-в-байт прежний. Модуль: `max_render::hd_text`
(`HdGlyphAtlas`, `HdFontAtlas`, `HdFonts`, `draw_text_hd`,
`draw_text_hd_shadowed`, `draw_text_hd_outlined`, `draw_text_line_hd`).

## Пошаговое ТЗ (R0–R7)

- **R0** — измерения (VRAM, объём HD, выбор транскодера) + решения развилок.
- **R1** — загрузчик/манифест (`max_assets::remaster`) + fallback.
- **R2** — build-time `basisu`→`.ktx2` в CI (детерминизм: одна машина, hash).
- **R3** — HD-тайлы карты (предзапечённый RGBA; циклические слоты 96–127 —
  индекс-карта HD-текселей и анимация от палитрового снимка, остальное запечено).
- **R4** — HD-спрайты юнитов (recolor/brightness/cycles по развилке 1).
- **R5** — HD-хром UI (FRAMEPIC/панели/кнопки/меню).
- **R6** — HD-шрифты (растровый битмап-атлас GNW ×2/×4; TTF не используется).
- **R7** — режим-переключатель, детерминизм, DoD (golden 1:1 байт-в-байт, HD-golden, soak).

## Интеграция R7: переключатель и HD-кадр

R3–R6 — слои подмены; R7 собирает их в один кадр и включает режимом.

**Режим.** `max_render::render_scale::PresentationMode::{PixelPerfect, Hd}` +
`RenderScale` (`S = 2/4`); CLI — `--hd` (по умолчанию `S = 2` — рекомендация R0),
`--hd-scale N` (`N ∈ {1,2,4}`, `N = 1` — pixel-perfect через тот же
переключатель; `×3`/`×8` отвергаются при разборе аргументов, ассет-тега для них
нет), `--remaster-dir DIR` (по умолчанию `max-brh/target/remaster`).
`PresentationMode::from_flags` — единственная нормализация флагов;
**режим запуска без флагов — HD ×2** (`settings::DEFAULT_RENDER_SCALE =
RenderScale::Hd2`, цель `VideoChoice::default()` — `1280×960`), pixel-perfect
включается явно и в нём `HdPresenter::load` **ничего не резолвит**.

**Авто-режим (2026-11-30).** `DEFAULT_RENDER_SCALE` — только стартовый
множитель: запуск без презентационных переключателей (`--hd`/`--hd-scale`,
`--resolution`, `--scale N`, `display.*`, `window.scale`, выбор Setup) включает
адаптивный `S` (`adaptive-scale.md`): на старте, ресайзе и fullscreen
выбирается наибольший `S ∈ {1,2}`, чей кадр `640·S × 480·S` покрывает
контент-область окна (`k <= 1`, 1:1 или даунскейл), а HD-слои перезагружаются
на лету. Авто-S ограничен `×2`: CPU-кадр `×4` — ~67 мс (~15 fps), поэтому
`S = 4` остаётся явным выбором (`--hd-scale 4`, `display.scale: 4`), а окно
крупнее кадра `×2` растягивает его. Явный переключатель или выбор в `Setup`
отключает правило.

**Владелец слоёв.** `max_app::hd::HdPresenter` строит один раз на запуск
`HdTerrainAtlas` (теги `terrain_tile_<WORLD>_<ID>_x<S>`), `HdChrome`
(`chrome_*_x<S>`, fallback-источник — `ChromeSource` из `FRAMEPIC`),
`HdFonts` (`font_*_x<S>`) и по `HdSpriteBank` на каждый загруженный спрайт
(`unit_sprite_*`/`unit_shadow_*`), плюс общий ограниченный `HdSpriteCache`.
`RemasterCache::resolve` Fallback — по-ассетный; `HdPresenter::stats()` считает,
сколько ассетов реально подставлено.

**Кадр.** `App::render_frame_hd` (и `ui::render_session_hd` для игрового экрана)
рисует `640·S × 480·S`:

1. фон окна — HD `FRAMEPIC` (`draw_frame_with_fallback`: нет ассета — исходная
   палитровая картинка nearest-апскейлом `×S`);
2. карта в области `MAIN_MAP` — с `×S`-камерой (`Viewport::scaled`: экран и
   `zoom` умножаются, мировые координаты и видимые клетки те же), поэтому тайлы
   из `HdTerrainAtlas`, юниты из `HdSpriteBank` (`HdSpriteRenderer` с тем же
   кадром/командой/яркостью/циклом, что и 1:1), а наложения (сетка, селектор,
   путь, метки) масштабируются геометрией камеры сами;
3. слои интерфейса, разложенные в 640×480 (панели, модальные окна), рисуются
   1:1 в пустой буфер и композитируются nearest-апскейлом `×S` — это и есть
   по-ассетный fallback для UI-картинок (`A = 0` — «не тронуто», HD-кадр
   остаётся виден);
4. рамка сообщения (`MessageManager_DrawMessage`) размечается и рисуется сразу
   в `×S` с HD-атласом `Font5` (`panels::draw_status_message_hd`);
   остальной текст интерфейса — `×S`-апскейл 1:1 (по инварианту R6 он совпадает
   с HD-атласом, если атлас — точный апскейл).

`PixelPerfect` в этот слой не заходит: `render_frame` остаётся прежним
байт-в-байт, HD-кадр строится по HD-режиму (по умолчанию) или явному `--hd`;
пиксель-точный путь — явный `--hd-scale 1`/`--resolution 640x480`.

**Презентация.** `SdlWindow::set_render_scale` (R3) включает `×S`-кадр и
фильтр финального аплоада: `Nearest` в `PixelPerfect` и `PixelArt` в HD
(`FilterMode`, решение владельца 2026-11-28, `scaling-quality.md`). При
`k < 1` (адаптивный суперсэмплинг) финальный blit линейный — Canvas
`ScaleMode::Linear`, GPU `Filter::Linear` (решение 2026-11-30). `PixelArt`
существует с SDL 3.4, поэтому на более старой линкованной библиотеке окно
откатывается на `Nearest` с одной строкой в лог. Окно создаётся размером
рендер-кадра (`640·S × 480·S` точек) с сохранением целочисленного
nearest-масштаба; клики/мышь остаются в 640×480 (`ScreenGeometry::window_to_frame`
делит на `S`). Меню (не игровой экран) в HD-режиме — nearest-апскейл 1:1-кадра.
`Alt+Enter` переключает полноэкранный режим в обе стороны: окно запоминает
точечный размер до входа и возвращает его на выходе (выбранное разрешение
сохраняется), а `S`/цель/логический кадр не меняются.

**Стандартные разрешения окна (`window-resolutions.md`).** Поверх `×S`-кадра
добавлен слой целевого разрешения окна (решение владельца 2026-11-28):

- `TargetResolution` (`max_render::window_resolution`) — 9 стандартных целей
  (640×480, 800×600, 1024×768, 1280×960, 1280×720, 1366×768, 1600×900,
  1920×1080, 1920×1440) и скрытый legacy-alias 2560×1920. Цель — размер
  **окна** в точках, не рендер-кадра; `S` — наибольший `S ∈ {1,2,4}` с
  `fit ≥ 1` (`1280×960 → S=2`, `1920×1080 → S=2`, `1920×1440 → S=2`,
  2560×1920 → `S=4`).
- `FractionalFrameScale` (`max_render::frame_scale`) — точная целочисленная
  дробная раскладка рендер-кадра в окне: `content = ceil/floor` по рациональному
  `k`, поля по центру (16:9 — letterbox по бокам), `window_to_frame`/`
  frame_to_window` обратимы на уровне кадра; на целых окнах раскладка
  **совпадает** с историческим `FrameScale` (гарант golden 1:1).
  `ScreenGeometry::fit` использует дробную раскладку, легаси-аксессоры
  `scale()`/`frame_scale()` остаются для диагностики и `--scale`.
- `SdlWindow::new_with_resolution`/`reopen_with_resolution` — окно открывается
  **точно** `W×H` точек (не рендер-кадр × масштаб окна); общий помощник с
  `reopen_with_render_scale`.
- Параметры: `--resolution WxH`, `settings.jsonc display.resolution` (семантика
  — целевой размер окна), `Setup → Resolution` — циклическая ячейка по 9
  позициям (клик/Space/Left-Right). Приоритет CLI > jsonc > дефолт; конфликты
  (`--resolution` + `--scale`, несовпадение `S` с `--hd-scale`, `display.scale ↔
  display.resolution`, `display.resolution` + `window.scale`) — видимые ошибки.
- Презентация only: цель и `S` не входят в `App::render_frame`,
  `snapshot_bytes`/`state_digest` и golden 1:1 не зависят от окна; FXAA
  по-прежнему работает в рендер-кадре, blit масштабирует его в `content_rect`
  (`gpu_aa::blit_regions` учитывает fractional-источник).

**GPU-AA (`--aa`).** Сглаживание — параметр **слоя вывода**, а не рендера
(`development/gpu-aa-design.md`, решение владельца 2026-11-27; CPU-SSAA
отменён): режим `aa ∈ {Off, Fxaa, Smaa}` (`AaMode`), кадр всегда
`640·S × 480·S`, а `SdlWindow::present` выбирает путь. Ключевое:

- `aa = Off` — исторический Canvas-путь (upload + copy), **байт-в-байт**;
  при `S = 1` режим **принудительно Off** (golden 1:1 байт-в-байт);
- `aa = Fxaa` — один FXAA-проход **в разрешении кадра** на SDL3 GPU
  (Vulkan/SPIR-V, `max_render::gpu_present`), затем blit в `content_rect`
  swapchain **всегда nearest**: сглаживание применяется до апскейла, не после,
  и двойной фильтрации (FXAA + билинейный апскейл) нет;
- `aa = Smaa` — три прохода **в разрешении кадра** (обнаружение краёв → веса
  смешивания с LUT `AreaTex`/`SearchTex` → смешивание соседей), затем тот же
  nearest-blit. Дороже FXAA на **0,10 мс при `S=2`** и **0,12 мс при `S=4`**
  (замер `gpu_aa --bench`, `profiling.md`), поэтому режим включён как обычный
  выбор `Setup → Antialiasing`;
- **uniform (whole-frame)**: сглаживается весь кадр `640·S × 480·S` (окно
  показывает сам игровой кадр, без полосы меню), окно не переоткрывается при
  смене режима;
- `settings.jsonc` — `display.aa` (`"off"`/`"fxaa"`/`"smaa"`; числа прежнего
  SSAA — ошибка запуска), CLI — `--aa off|fxaa|smaa`, GUI — диалог `Setup`
  главного меню (`Resolution`/`Antialiasing`/`GPU adapter`,
  `crate::preferences`); приоритет на запуске **CLI > jsonc > дефолт Off**;
  выбор `Resolution`/`Antialiasing` действует до выхода, выбор **`GPU adapter`**
  пишется в `settings.jsonc` (`display.gpu_adapter`) и переживает запуск;
- GPU-адаптер: SDL 3.5 выбирает Vulkan-адаптер сам и даёт только класс
  (`high-performance`/`low-power`); строка `GPU adapter` показывает **имена**
  адаптеров из probe-запроса (`SDL_PROP_GPU_DEVICE_NAME_STRING`), выбор
  пересоздаёт устройство AA на этом классе, неизвестное имя — видимый fallback
  на адаптер по умолчанию (`gpu-aa-design.md`);
- VRAM: квота `HdStats` остаётся `×S`-слоями (`64`-МБ порядок): FXAA-текстуры —
  две на кадр `640·S`, SMAA — четыре (+ `AreaTex` 160×560 RG8 ≈ 175 КиБ и
  `SearchTex` 64×16 R8 = 1 КиБ, один раз на устройство), CPU-рам не растёт;
- 60 fps: GPU-проход не входит в CPU-бюджет кадра; `hd_frame_bench` меряет
  CPU-кадр `S` и от `aa` не зависит. Замер AA-стоимости — `gpu_aa --bench`
  (release, `S=2`: FXAA 0,03 мс / SMAA 0,14 мс; `S=4`: FXAA ≤0,08 / SMAA 0,16 мс,
  `profiling.md` §«Бенч AA»); 200 fps — жёсткий лимит главного цикла
  (`FrameLimiter`, `max_app::presentation`).
**Гейты (DoD R7).**

- `PixelPerfect` — байт-в-байт: golden 1:1 и `presentation_gate` не меняются;
  `--hd` не входит в 1:1-путь (и в тестах, и в коде).
- HD-golden «по источникам, не по окну»: HD-кадр есть функция исходных ассетов
  и `S`; при слоях, являющихся точным nearest-апскейлом исходников, HD-кадр
  **байт-в-байт равен `×S`-апскейлу 1:1-кадра** (включая спрайты:
  `hd_unit_sprites_equal_the_upscaled_1to1_drawing`), и не зависит от окна/DPI.
- Детерминизм: `snapshot_bytes`/`state_digest` при рендере в HD совпадают с
  1:1-прогоном (`presentation_gate::hd_presentation_does_not_change_the_snapshot_or_digest`).
- VRAM/soak: `HdStats::fits_quota` против квоты R0 (105 MiB при `S=2`, 420 MiB
  при `S=4`), ограниченный кэш реколора, прогон HD-кадров не трогает состояние;
  `tiles_bytes` включает индекс-карты циклических тайлов (1 B/HD-тексель: +2,3 МиБ
  при `S=2` / +9,0 МиБ при `S=4` на самый тяжёлый мир SNOW_5 — 104,3/401,0 МиБ
  из 105/420); замер кадра — `examples/hd_frame_bench` (`cargo run -p max_app
  --no-default-features --release --example hd_frame_bench -- --scale 2`).
- GPU-AA: `aa = Off` — байт-в-байт текущий HD-кадр
  (`the_hd_frame_is_the_current_hd_frame`), `snapshot_bytes`/`state_digest` не
  зависят от режима
  (`presentation_gate::antialiasing_does_not_change_the_snapshot_or_digest`),
  `S = 1` принудительно Off (`settings::resolve`), поэтому golden 1:1 не
  меняется. Синтетический гейт FXAA/SMAA — `max_render/examples/gpu_aa.rs`
  (`--aa fxaa|smaa` сглаживает края, плоские участки не меняет; `--dump`
  выгружает AA-таргет PPM для попиксельного сравнения; нужен GPU-девайс,
  поэтому вне headless `nextest`). Перф-гейт AA — `gpu_aa --bench`
  (`profiling.md`): стоимость SMAA при `S=2` ≤ 0,2 мс, итоговый fps не ниже 50.
- GPU-адаптер: `display.gpu_adapter` (jsonc) + строка `GPU adapter` диалога
  `Setup`; probe-список — `GpuPresenter::probe_adapters`, класс устройства —
  `SDL_PROP_GPU_DEVICE_CREATE_PREFERLOWPOWER_BOOLEAN`, сохранение —
  `settings::save_gpu_adapter` (текст файла с комментариями сохраняется),
  чистые тесты — `max_render::gpu_adapter`, `max_app::settings`,
  `max_app::preferences`.
- Тесты: `max_app/tests/hd_presentation.rs` (HD-golden/VRAM/soak),
  `max_app/tests/presentation_gate.rs` (+HD-профиль и AA-детерминизм),
  `max_render::gpu_aa` (клип blit-регионов, uniform-блок), unit-тесты
  `max_render::render_scale`/`frame_scale`/`hd_text`/`viewport` и `max_app::hd`.
  `max_render::render_scale`/`frame_scale`/`hd_text`/`viewport` и `max_app::hd`.

**Ограничение фазы.** Интерфейс (панели, меню, диалоги) остаётся 640×480 и
попадает в HD-кадр nearest-апскейлом: покадровый HD-UI — отдельная фаза (GPU/
атласная раскладка), как и сырой GPU-бэкенд после R7. Живая проверка «60 fps»
зависит от машины: R0 измерил CPU-рендерер `×2` в ~21 мс (47 fps) и `×4` в
~83 мс (12 fps) на референсной машине, поэтому `S=4` в CPU-пути остаётся
неиграбельным до GPU-фазы.

## Guardrails (сводно)

1. Оракул read-only; ремастер — удаляемый кэш + отдельный манифест.
2. HD не импортирует/не мутирует `max_core`.
3. `PixelPerfect` (S=1) байт-в-байт — расхождение = блокер.
4. По-ассетный fallback.
5. Режим фильтрации — глобальный, не точечный: только `Nearest` (PixelPerfect)
   и `PixelArt` (HD); linear исключён (решение владельца 2026-11-28,
   `scaling-quality.md`).
6. Слои однонаправленные.
7. Энкодер детерминирован (pin basisu + одна машина + hash).
8. Тесты по типам; комментарии — английские.

## Риски

Реколор/яркость/циклы vs RGBA (развилка 1); бэкенд BC7/ASTC (SDL не грузит); VRAM
(HD-спрайты × кадры); сдвиг фильтрации (`PixelArt` в Hd требует SDL ≥ 3.4,
иначе fallback `Nearest`); семантика слотов палитры
(контракт художника); офф-бай-ван при S=2,3; затемнение теней; метрики шрифта.

## Сводка ссылок

`max_render/src/{buffer,frame_scale,presentation,sdl_window,palette,sprite_atlas,terrain,map_render,viewport,text,ui,layout}.rs`;
`max_assets/src/{res,sprite,image,wrl,markers,cursor}.rs`; `max_app/tests/presentation_gate.rs`;
`development/asset-storage.md` (§Ремастер), `render-modern-systems.md`, `sdl-ui-integration.md`;
оракул `max-cpp-port/src/{gfx,window_manager,resource_manager,world,text}.cpp`.
