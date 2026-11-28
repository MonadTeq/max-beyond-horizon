# Размытие при масштабировании — анализ и план

Версия 0.1 (Графический программист) · 2026-11-28.

## Где возникает мыло (единственная точка)

**Финальный blit окна.** `RenderScale::filter()` = Linear в Hd → при любом k≠1 весь готовый кадр растягивается билинейно (`sdl_window.rs present_canvas`, `gpu_present.rs` blit). k≠1 — штатный случай: 1920×1080 (S=2, k=1.125), 1920×1440 (k=1.5), любой ручной ресайз окна.

**НЕ мыло:** сэмплинг тайлов (`render_tile_into`/`render_tile_cpp_into` — nearest), спрайты (`scale_pixels = v·zoom/64` — nearest), HD-слои (nearest на CPU) — всё бит-в-бит с оракулом, менять нельзя. Зерно при отдалении (zoom-out) — это отбрасывание текселей, не мыло.

## PIXELART в вендоре

- SDL 3.5.0: `SDL_SCALEMODE_PIXELART` есть (с 3.4.0), все бэкенды.
- sdl3-sys 0.7.3: биндинг есть.
- **sdl3 0.22.1: варианта нет** — нужен vendor-патч крейта (2-3 строки: enum + From/TryFrom), по образцу sdl3-src-fork.
- GPU API: PIXELART нет (только Nearest/Linear) — эмуляция шейдером = фаза 2.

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
