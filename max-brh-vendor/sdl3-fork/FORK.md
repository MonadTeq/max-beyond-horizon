# sdl3-fork — вендор-патч крейта `sdl3`

Локальный форк Rust-крейта **`sdl3` 0.22.1** (crates.io, репозиторий
`https://github.com/vhspace/sdl3-rs`) для клиента M.A.X. : Beyond Rust Horizon.

## Зачем

Ремастер выводит HD-кадр с фильтром `SDL_SCALEMODE_PIXELART` (решение владельца
2026-11-28, `max-brh-docs/development/scaling-quality.md`): nearest-сэмплинг с
улучшенным масштабированием пиксель-арта — ровные блоки при дробном масштабе окна
`k`. Константа есть в SDL с 3.4 и в биндинге `sdl3-sys` 0.7.3, но обёртка `sdl3`
0.22.1 её не выставляет: `ScaleMode` знает только `Nearest`/`Linear`.

## Что изменено

Единственный файл — `src/sdl3/render.rs`, enum `ScaleMode` и его конверсии:

| Место | Изменение |
|---|---|
| `enum ScaleMode` | добавлен вариант `PixelArt = SDL_ScaleMode::PIXELART.0` (комментарий `// FORK:`) |
| `impl From<ScaleMode> for SDL_ScaleMode` | ветка `PixelArt -> PIXELART` |
| `impl TryFrom<SDL_ScaleMode> for ScaleMode` | ветка `PIXELART -> PixelArt` |

Больше ничего не меняется: `src/`, `build.rs`, `LICENSE` и `README.md` — копия
crates-пакета как есть. Примеры и интеграционные тесты upstream в форк не
включены (воркспейс их не собирает), dev-dependencies из `Cargo.toml` убраны,
`autolib/autobins/autoexamples/autotests/autobenches` сохранены.

**Версия пакета** оставлена `0.22.1` — она должна удовлетворять требованию
`sdl3 = "0.22"` из `max-brh/crates/max_render/Cargo.toml`; при обновлении
upstream-крейта форк пересобирается от новой версии с тем же патчем.

## Подключение

`max-brh/Cargo.toml`:

```toml
[patch.crates-io]
sdl3 = { path = "../max-brh-vendor/sdl3-fork" }
sdl3-src = { path = "../max-brh-vendor/sdl3-src-fork" }
```

Проверка: `cargo tree -p max_render --features sdl-from-source -i sdl3` должен
показывать путь `max-brh-vendor/sdl3-fork`, а не `registry+https://github.com/rust-lang/crates.io-index`.

## Рантайм-защита

`ScaleMode::PixelArt` — значение **2**, которое понимает только SDL >= 3.4. В
сборке по умолчанию (`sdl-from-source`) линкуется SDL 3.5.0 из
`max-brh-vendor/SDL`, но system-SDL/`sdl-vcpkg` сборки могут дать более старую
библиотеку, поэтому `SdlWindow::present_canvas` проверяет версию
(`SDL_GetVersion`) и при `SDL < 3.4` откатывается на `Nearest` с одной строкой в
лог. Сам форк версию не проверяет: это ответственность вызывающего кода
(см. `max_render/src/sdl_window.rs`).
