# Каталог оригинальной игры

Сюда должен быть помещён **оригинал игры M.A.X. (Interplay, 1996)** — файлы
`MAX.RES`, карты `*.WRL`, звуки `*.SPW`, портреты `*.FLC`, видео `*.MVE`,
музыка `*.MSC` и файлы миссий кампании (`SAVE*.CAM` и т.д.).

## Почему каталог пуст в репозитории

Оригинальные файлы защищены авторским правом Interplay; лицензия на оригинал
есть только у владельца проекта. Поэтому **данные оригинальной игры не хранятся
в git** и не распространяются вместе с репозиторием — они берутся из локальной
копии владельца.

## Что сделать

1. Скопируйте файлы оригинальной игры в этот каталог.
2. Убедитесь, что здесь есть минимум: `MAX.RES`, `PATCHES.RES` (из
   `max-cpp-port/assets/`), `COLOR.PAL` и карты `*.WRL`.
3. Запустите игру с `--data-dir <путь к этому каталогу>` (в dev-раскладке
   репозитория данные находятся автоматически по маркеру `max-original`).

Файлы этого каталога игнорируются git (`.gitignore`): они **никогда не должны
попадать в коммиты**.

## CI / релиз

Release-конвейер (`.github/workflows/release.yml`) **не** берёт каталог из git —
его там нет. Каждая job (`inventory`, `windows`, `linux`):

1. восстанавливает `max-original/` из Actions-кэша по ключу
   `MAX_ORIGINAL_DATA_CACHE_KEY` (repo variable; по умолчанию `max-original-v1`);
2. выполняет шаг **Preflight**: проверяет `max-original/MAX.RES`,
   `max-cpp-port/assets/PATCHES.RES` и `max-cpp-port/assets/maxint.json`.

Если данных нет, job падает **сразу** с сообщением вида
`::error::add the licensed original as a secret/cache: max-original/ is not in git`
и не доходит до staging — молчаливой сборки без данных не бывает.

### Как наполнить кэш

Кэш наполняет владелец с раннера, на котором лежит лицензионная копия, например
через отдельный `workflow_dispatch`-job на self-hosted раннере:

```yaml
on: workflow_dispatch
jobs:
  seed:
    runs-on: [self-hosted, max-original]
    steps:
      - uses: actions/checkout@v4
      - run: test -f max-original/MAX.RES   # копия уже лежит вне workspace
      - uses: actions/cache/save@v4
        with:
          path: max-original
          key: max-original-v1
```

Секрет репозитория для 368 МиБ не подходит (лимит GitHub — 48 КиБ), поэтому
используется именно кэш; при смене ключа задайте `MAX_ORIGINAL_DATA_CACHE_KEY`.
Альтернатива для релиза — запустить `release.sh` локально на машине с данными.

## Тесты

Тесты, которым нужны реальные данные, помечены
`#[cfg_attr(not(has_original_data), ignore = "...")]` (и аналогичными
`has_max_res`, `has_crater3`, `has_patches_fixture`, `has_inventory_data`).
На чистом чекауте они попадают в `skipped` JUnit-отчёта; на машине с данными
реально бегут.

Признак «данные есть» вычисляется build-скриптом на этапе сборки. Если данные
добавлены **после** сборки, нужен пересбор: `touch max-brh/crates/*/build.rs`
или `cargo clean -p max_core -p max_app -p max_assets -p max_render`. Иначе
`cfg(has_*)` останется прежним (тесты продолжат пропускаться, но не упадут).
