# Триаж golden/QA-гейтов (2026-11-24)

Результат триажа 4 предсуществующих красных гейтов (baseline Stage A). Метод —
`git bisect` по файлам боя/снарядов/сейва (фазы 2/3). **Реальных багов не найдено —
все 4 «устарело» (осознанные изменения фаз A.2–A.4).**

| # | Гейт | Вердикт | Коммит / причина |
|---|---|---|---|
| 1 | `missile-line.qa` (assert ≤1.5 px) | **устарело** | `f2fd36d` (AI A.4): `KillUnit` ведёт на огневую позицию (`AiAttack_ChooseSiteForAttacker`), танк-цель ушёл (26,22)→(26,21) → `fire_on` сместился, снаряд в полёте 2 кадра (было 3). Прямая 0.00 px. |
| 2 | `save-load.qa` (units=14 vs 20) | **устарело** | `73b9d38` (AI A.3): ИИ строит; стройплощадки — юниты-декали → 20 юнитов (RED 7 + GREEN 13). В сейве 20, после load 20 — **потерь нет**. |
| 3 | golden `combat-tb-after-ai` (2.99 %) | **устарело** | `ae84335` (A.2, 1.544 %) → `f2fd36d` (A.4, 2.99 %): позиции юнитов ИИ + обломки. Кадры боя ≤0.67 % — боевая логика не менялась. |
| 4 | golden `missile-line-1/2` (1.86/2.10 %) | **устарело** | та же причина, что №1 (`f2fd36d`): смещение клетки прицела + шаг снаряда 48 px. |

## Действия

- `missile-line.qa` — обновлена последовательность (2 кадра в полёте + попадание), 3 эталона пересняты, `missile-line-3.png` удалён.
- `save-load.qa` — `assert units=20` ×2 + комментарий-разбор ростера.
- `combat-tb.qa` — комментарий-диагноз; эталон `after-ai` переснят.
- Документация: `qa-plan.md`, `scripts/README.md`.

## Правило на будущее

«Устарело» — диагноз с указанием коммита и причины; обновление эталона — **только**
с комментарием «какой коммит, что изменилось». Реальный дрейф (не осознанный) —
**не обновлять эталон, чинить**.

## 2026-11-28 — имена экземпляров юнитов («Mk II Scout 7»)

Осознанное изменение презентации (анализ
`max-brh-docs/analysis/unit-name-group-select.md` §1; рабочее дерево, без коммита):
угловой портрет, полоса описания, заголовок `UnitStats`, список ремонтного
ангара и оверлей имён рисуют `UnitInfo::GetDisplayName` — `"Mk <roman> <name>"`,
где `<name>` — `GetName` (`"Tank 7"` для неназванного юнита, а не только тип).
Дрейф — исключительно текст имени; остальные пиксели совпадают.

| Кадр | Было (HEAD) | Стало | Дельта | Причина |
|---|---|---|---|---|
| `panels/panel-names.png` | 0.906 % (`ok`) | 1.759 % | +2600 px | имена над юнитами: `"Mk I Tank 1"` вместо `"Tank"` |
| `production/build-done-waiting.png` | ~0.881 % (`ok`) | 1.040 % | +487 px | портрет/описание: `"Mk I Training Hall 1"` |
| `production/factory-unit-ready.png` | ~0.919 % (`ok`) | 1.119 % | +615 px | то же + оверлей имени |
| `production/factory-unit-label-blink.png` | ~0.919 % (`ok`) | 1.119 % | +615 px | то же |

Эталоны пересняты из `max-brh-qa/out/{panels,production}`. Проверено на baseline
(HEAD без изменений): дрейф `panel-names`/`build-done-waiting`/`factory-unit-*`
укладывался в порог 1 %, то есть новые расхождения вызваны только форматом имени.

**Предсуществующие дрейфы не перепинены** (baseline тоже красный, к этой задаче
не относятся): `production/build-site-invalid|select` (1.84/1.88 % на HEAD),
`sp-tb-turn1` (2.12 %), `sp-full/game-moved|options` (1.76/2.08 %),
`missile-line-1|2|impact` (2.27/2.27/2.44 %), `edge-cases/edge-unicode-name`
(1.66 %), `victory/victory-options` (1.62 %). Официальный гейт `qa-all.sh`
(`visual-screens` + `preferences`) — PASS.

## 2026-11-28 — экран Reports и защёлка LOCK (рабочее дерево, без коммита)

Новые экраны, эталонов раньше не было; `golden/reports/*.png` сняты из
`max-brh/qa-out/reports` после `scripts/reports.qa` (PASS).

| Кадр | Что проверяет | Оракул |
|---|---|---|
| `reports/reports-units.png` | вкладка `Units` (`REP_FRME`, строки юнитов, фильтры, `Done`) | `reportmenu.cpp:674-730` |
| `reports/reports-casualties.png` | вкладка `Casualties` (шапка команд, потери по типам) | `:732-785` |
| `reports/reports-score.png` | вкладка `Score` (очки/эко-сферы, оси, график 50 ходов, лимит победы) | `:787-980` |
| `reports/reports-filters.png` | `Included:` Air off + возврат на `Units` | `:1416-1650` |

Проверено `qa_golden_check qa-out/reports ../max-brh-qa/golden/reports` — 0 px
дрейфа. Существующие эталоны (panels, unit-menu, visual-screens, preferences,
move-input, ai-turn, save-load, allocate, xfer, upgrade, research-help) —
PASS; движение `*D`-картинок за курсором и действие по отпусканию не изменили
пиксели эталонов за порог 1 %.

## 2026-11-29 — цвет подписи checked-кнопок панели: перепин `golden/panels`

**Диагноз.** Эталоны `golden/panels/panel-*` содержали **up-цвет** подписи у
checked-кнопок — тень `0xE6` (тёмно-красная, RGB `115,39,35`). Оракул
(`game_manager.cpp:7841-7844`, `Button::SetCaption` — `button.cpp:412-449`)
передаёт down-картинке `FontColor(0xA2, 0xA3, 0x24)`, т.е. **зелёную** тень
`0x24` (RGB `67,119,7`); то же на скрине оригинала 1.2b. Текущий рендер порта
корректен (`PanelButton::caption_colors(true)`), а гейт пропустил расхождение:
дельта подписи — 29…110 px (0.01…0.04 %), она тонула в предсуществующем дрейфе
карты ~0.79 % (порог 1 %).

**Перепин.** Эталоны пересняты из текущего `max-brh/qa-out/panels` после
`scripts/panels.qa` (PASS). `panel-names.png` уже был снят с `0x24` и не
изменился (0 px).

| Кадр | Было (HEAD) | Стало | Дельта | Перекрашено подписей (up→down) |
|---|---|---|---|---|
| `panel-colors.png` | up `0xE6` | down `0x24` | 0.799 % | 47 px |
| `panel-grid.png` | up `0xE6` | down `0x24` | 0.794 % | 34 px |
| `panel-hits.png` | up `0xE6` | down `0x24` | 0.795 % | 29 px |
| `panel-hits-ammo.png` | up `0xE6` | down `0x24` | 0.804 % | 66 px (HITS 29 + AMMO 37) |
| `panel-range.png` | up `0xE6` | down `0x24` | 0.798 % | 46 px |
| `panel-scan.png` | up `0xE6` | down `0x24` | 0.796 % | 34 px |
| `panel-status.png` | up `0xE6` | down `0x24` | 0.799 % | 46 px |
| `panel-survey.png` | up `0xE6` | down `0x24` | 0.799 % | 47 px |
| `panels-combined.png` | up `0xE6` | down `0x24` | 0.813 % | 110 px (GRID+HITS+COLORS) |
| `panels-off.png` | — | — | 0.787 % | 0 (checked-кнопок нет) |

**Дрейф карты — предсуществующий.** Во всех кадрах, кроме перекрашенных
пикселей подписи, изменилось ≈2400…2419 px (0.785 %) карты — одинаково во всех
кадровых сценах набора, включая `panels-off` без подписей. Карта рисуется кодом,
который эта задача не меняла (изменены только QA-проверка и эталоны), значит
расхождение было между HEAD-эталоном и HEAD-рендером ещё до правок, то есть
**не от последних задач**; оно остаётся и в других наборах эталонов.

**`main-menu.png` не перепинен** (вне задачи): в нём 2749 px (0.895 %) —
предсуществующее расхождение копирайта (`v1.04 (M.A.X. Rust client)` →
`v1.04 (BRH v0.1.28a)`, коммит `001493b`) и отрисовки подписей меню; для него
нужен отдельный триаж с атрибуцией коммита, а не «заодно». Проверка:
`qa_golden_check` — 11 кадров из 12 по 0 px (включая `panel-names`, уже
снятый с `0x24`), `main-menu` 0.895 % (< 1 %, `ok`).

**Почему одного гейта мало.** После перепина эталон совпадает с рендером
(0 px), но регресс «вернули up-цвет» даёт всего 29…110 px (0.01…0.04 %) — в
1 % порог `qa_golden_check` он **не попадёт** (проверено: 41 px = 0.013 % →
`ok`). Поэтому добавлена семантическая точечная проверка `assert
caption=NAME:up|down` (см. `scripts/README.md`): она сэмплирует **только**
пиксели глифов подписи и падает при чужой тени. Мутационный контроль: временно
возвращён up-цвет — `panels.qa` падает на `assert caption=grid:down` («тень
0x24: 0 px, чужой тенью 0xE6: 34 px»), `qa_golden_check` при этом остаётся
зелёным (0.013 %). После отката мутации — `panels.qa` PASS и 0 px по подписям.

Оракулы (`max-cpp-port/`, `max-original/`) не менялись.

## 2026-11-29 — статус юнита в угловом портрете: перепин `golden/allocate`

**Диагноз.** Порт рисовал в `WINDOW_CORNER_FLIC` вторую строку жёстко
(«Awaiting»/«Destroyed»). Теперь это `panels::unit_status_message` — точный порт
`GameManager_GetUnitStatusMessage` (`game_manager.cpp:7610-7649`), которую
`GameManager_UpdateInfoDisplay` (`:7677-7678`) выводит под именем. Дрейф —
исключительно текст статуса: ~77…96 px (0.025…0.031 %) на кадрах, где выбранный
юнит **не** в `ORDER_AWAIT` (сборка: `Build`; шахта: `PowerOn`; танк в движении:
`Move`). Кадры с `AWAIT` не изменились (старый текст совпадал с таблицей).

**Перепин.** `golden/allocate/allocate-selected`, `mine-work-a`, `mine-work-b`
пересняты из текущего `max-brh/qa-out/allocate` после `scripts/allocate.qa`
(PASS). Причина: этот набор устарел с `001493b` — тогда были пересняты только
`allocate-menu`/`allocate-set`, а в выбранных кадрах остались удалённая
отладочная строка (`LOCAL · turn 1 · Your turn · LMB select/move · RMB move …`,
§49.7), старое имя «Mining Station» вместо «Mk I Mining Station 1» (2026-11-28) и
старые координаты `030-022` вместо `031-023` (правка сетки 001-001) — 3003 px
(0.978 %) на HEAD. Новый статус добавил 88 px (0.029 %) и перевёл кадры через
порог 1 %: 3091 px (1.006 %). Все изменённые области — только текст UI (карта,
спрайты и симуляция совпадают), поэтому эталон переснят целиком; после перепина
0 px.

**Не перепинены (предсуществующий дрейф, красный и на HEAD):**

| Кадр(ы) | HEAD | После правок | Причина |
|---|---|---|---|
| `production/build-site-invalid`, `build-site-select` | 1.995 / 2.034 % | **те же пиксели** (6130/6248) | выбор площадки в порте — UI-режим, приказ остаётся `AWAIT`, статус не меняется; расхождение — карта, вне задачи |
| `sp-full/game-moved` | 1.896 % | 1.928 % (+96 px) | +96 px — статус «Moving»; остальное — карта (вне задачи) |
| `sp-full/options` | 1.966 % | 1.966 % | меню, статус не при чём |

Официальный гейт `qa-all.sh` (`visual-screens` + `preferences`) — **PASS**;
`build-cancel` 0.370…0.924 %, `production` (кроме двух предсуществующих) —
прочие кадры < 1 %, `visual-screens`/`move-input`/`unit-menu`/`panels`/`xfer`/
`reports` — PASS. Семантический контроль статуса — `max_app/tests/portrait_status.rs`
(32 табличных случая + кадровая проверка второй строки портрета), поэтому даже
при дрейфе < 1 % регресс «вернули хардкод» ловится тестом.

Оракулы (`max-cpp-port/`, `max-original/`) не менялись.


## 2026-11-30 — подписи кнопок панели по Y + окно Save/Load 1:1: перепин

**Диагноз 1 (подписи).** `PanelButton::caption_position()`
(`max-brh/crates/max_app/src/panels.rs`) центровал строку в сжатой области, но
затем прибавлял `offset_y` — `Button::SetCaption` (`button.cpp:412-450`)
строит `Rect {0, 0, w-x, h-y}` и центрирует **в нём** (`uly_caption =
((h-y) - Text_GetHeight()) / 2 + r->uly`, `r->uly = 0`), то есть `y` не
добавляется. Все подписи панели стояли на `y` px ниже оракула: FILES/PREF +2,
3×3 (`y=2`) +2, COLORS/RANGE/NAMES (`y=4`) +4. Та же ошибка «сдвиг вместо
сжатия» была в меню X-FER (`SetCaption(caption, 1, 2)`): +2 по Y и +1 по X.
Исправлено единой `max_render::text::button_caption_position` (оракул в одном
месте; unit-тест `button_caption_offsets_shrink_the_area_instead_of_shifting_the_text`).

**Диагноз 2 (окно Save/Load).** Экран перерисован по `saveloadmenu.cpp`:
`Save/Load Menu` в (229,5) без вертикальной центровки, слоты `FILE*_UP` с
плашками `FNAME_*`/`FTYPE_*` и номером в 40×70, описание в (45,42); нижний ряд
`Save`/`Quit`/`Return`/`?`/`Load` (243 — новый `Quit` → главное меню).
Убран порт-специфичный блок `Name:` (16,8) и превью «Turn/planet/units/teams».

| Кадр | Дрейф | Причина |
|---|---|---|
| `panels/panel-*.png` (10 шт.) | 0.602–0.605 % | подписи панели выше на 2–4 px |
| `save-load/save-menu.png` | 4.529 % (13 913 px) | новое окно 1:1 + `Quit`/`?` |
| `save-load/save-menu-quit.png` | новый | кнопка `Quit` (243,438) |
| `save-load/after-load.png` | 0.823 % | подписи панели в игре |
| `visual-screens/game.png` | 0.734 % | подписи панели |
| `visual-screens/mine-selected.png` | 0.967 % | подписи панели |
| `visual-screens/portrait.png` | 0.869 % | подписи панели |
| `visual-screens/survey.png` | 0.869 % | подписи панели |
| `visual-screens/survey-button.png` | 0.969 % | подписи панели |

Эталоны пересняты из `max-brh/qa-out/{panels,save-load,visual-screens}`.
Предсуществующий дрейф `main-menu` (0.895 %, не связан с задачей) **не
перепинен**: эталоны `panels/main-menu.png` и `save-load/main-menu.png`
возвращены к HEAD. `visual-screens/new-game-tips|planet|landing` (0.12–0.34 %)
тоже не трогались. После перепина `qa_golden_check` на все три набора — PASS,
0 px на затронутых кадрах.

## 2026-12-01 — цвет подписей меню приказов юнита + убрана линия маршрута

Два осознанных изменения презентации (snapshot/CRC не затронуты):

1. **Подписи попапа команд юнита — золотые, а не зелёные.** Оракул:
   `GameManager_InitPopupButtons` — `button->SetCaption(caption, -1, 2)`
   (`game_manager.cpp:3640`) без явных цветов, то есть действуют дефолты
   `button.hpp:91-92`: `Fonts_GoldColor(165, 175, 199)` на up-картинке и
   `Fonts_DarkOrageColor(5, 56, 199)` на down (`button.cpp:419-449`,
   `fonts.cpp:24-25`). Порт рисовал `COLOR_GREEN (0x02)` — это карта-цвет, а не
   `FontColor` этого меню. Исправлено в `unitmenu::draw`
   (`draw_text_gnw_shadowed` + `button_caption_position(rect, -1, 2, …)`).
2. **Убрана ломаная предпросмотра маршрута.** Оракул рисует маршрут только как
   `unit->path->Draw` — треугольники `Paths_DrawMarker` (`game_manager.cpp:936-951`,
   `groundpath.cpp:436-556`, `paths.cpp:376-395`); между кликом и путём приказа на
   карте нет ничего. Порт-специфичная `hud::draw_path_preview` (сплошная зелёная
   линия) удалена вместе с обоими вызовами (`render::draw_selected_unit_path`,
   `hud::render_hud`).

| Кадр | Было (baseline HEAD) | Стало до перепина | Дельта | Причина |
|---|---|---|---|---|
| `unit-menu/unit-menu-tank.png` | 0.875 % | 1.028 % | +0.153 % | золотые подписи |
| `unit-menu/unit-menu-sentry-on.png` | 0.903 % | 1.056 % | +0.153 % | то же |
| `unit-menu/unit-menu-builder.png` | 0.931 % | 1.102 % | +0.171 % | то же |
| `unit-menu/unit-menu-targeting.png` | 0.875 % | 1.028 % | +0.153 % | то же |
| `unit-menu/unit-menu-load.png` | 1.093 % | 1.279 % | +0.186 % | то же |
| `unit-menu/unit-menu-infiltrator.png` | 0.922 % | 1.120 % | +0.198 % | то же |
| `move-input/move-preview.png` | 0.939 % | 0.968 % | +0.029 % | убрана линия (≈90 px на один шаг) |

Эталоны пересняты из `max-brh/qa-out/{unit-menu,move-input}`; после перепина
`qa_golden_check` ⇒ **0 px**. Дрейф без изменений (не тронут, не связан с
задачей): `unit-menu/self-destruct-arm` 1.057 %, `move-input/mine-selected`
1.006 % — тот же формат имён инстансов (`Mk I …`), что и в записи 2026-11-28;
на HEAD они уже красные. Официальный гейт `qa-all.sh` (`visual-screens` +
`preferences`) — PASS, затронутых кадров там нет.

## 2026-12-01 — экран отчётов: строки статистики по категориям юнита

**Диагноз.** Строка `Units` рисовала изобретённую компактную строку
`Hits h/m  Cargo a/t` (`reports::draw_units`), а оракул на её месте рисует четыре
строки `ReportStats_Draw` (`reportstats.cpp:508-612`, вызов — `reportmenu.cpp:703-708`
с окном `ulx+117 … ulx+260`, 50 px). Из-за этого у производственных зданий,
шахт, энерго-генераторов и исследовательских центров не было их данных:
`ReportStats_DrawCommonUnit` (`:360-418`, мощность), `ReportStats_DrawStorageUnit`
(`:420-477`, рабочие/жизнеобеспечение), `ReportStats_DrawPointsUnit`
(`:479-506`, очки эко-сферы) и склад комплекса шахты/хранилища (`:564-610`), а
строка обрезалась по 140 px (видно было `Cargo 12/`).

**Исправление.** Блок рисуется теми же четырьмя строками, что и угловая панель
(`panels::report_rows_for` — строки `ReportStats_Draw` без порт-надстройки
фабричного `USAGE`), геометрия — `panels::stat_row_rect` (`ReportStats_DrawRowEx`,
`:196-211`), пипсы — `panels::draw_stat_rows` (`SI_*`/`EI_*`), плюс разделительные
линии строк 0–2 (`ReportStats_DrawRow`, `0x3C`). Данные — из состояния,
snapshot/CRC не затронуты.

| Кадр | Было (HEAD) | Стало | Дельта | Причина |
|---|---|---|---|---|
| `reports/reports-units.png` | — | — | 2.895 % (8892 px) | четыре строки статистики вместо компактной строки |
| `reports/reports-filters.png` | — | — | 2.895 % (8892 px) | то же (та же строка `Units`) |

Эталоны пересняты из `max-brh/qa-out/reports` после `scripts/reports.qa` (PASS);
после перепина `qa_golden_check` ⇒ **0 px** на обоих кадрах,
`reports-casualties`/`reports-score` — без изменений (0 px). `reports-closed.png`
по-прежнему без эталона (кадр партии, не экран отчёта; эталон не добавлялся).
Семантический контроль — `max_app/tests/reports.rs`
(`the_units_report_rows_*`: завод/шахта/генератор/исследовательский центр/эко-сфера,
плюс `the_units_row_statistics_block_matches_the_oracle_bounds`),
поэтому регресс «вернули компактную строку» ловится и при дрейфе < 1 %.

Оракулы (`max-cpp-port/`, `max-original/`) не менялись.

## 2026-12-01 — диагональное движение, анимация генераторов в HD, окно выхода по Esc

Три задачи владельца (2026-12-01). **Предсуществующий дрейф эталонов не
перепинивался**: baseline (HEAD без этих правок, git stash -u) даёт
**те же числа**, что и ветка с исправлениями — сверено по 11 наборам
(production, upgrade, esearch, move-input, unit-menu, xfer,
i-turn, sp-tb, combat-tb, missile-line, uild-cancel); например
missile-line-1/2/impact = 8693/9401/9848 px и на baseline, и с правками,
production/build-done = 4408 px в обоих прогонах. Дрейф вызван более ранними
изменениями презентации (in-match UI nearest ×S: панель/портрет), к этим задачам
не относится; официальный гейт isual-screens + preferences — PASS.

**Перепин одного утверждения QA (поведение, не кадр):**

| Скрипт | Было | Стало | Причина |
|---|---|---|---|
| `save-load.qa` (строка после хода ИИ) | `assert units=21` | `assert units=20` | диагональный шаг больше не отменяется занятой угловой клеткой (unit_move: клетка входа = цель шага grid + DIRECTION_OFFSETS[angle], а не x >> 6/y >> 6 на общем угле четырёх клеток). Строитель ИИ проходит диагональ и завершает 1×1 `MaterialStorage` на ход позже. Юниты не теряются: save/load возвращает ровно те же 20; потерь и «залипаний» нет. |

**Новые эталоны:** нет (edge-cases.qa получил кадр `edge-exit-dialog` без
эталона — документ окна выхода; набор `edge-cases` не входит в golden-гейт).

**Семантические гейты вместо пиксельных:**

* max_core/tests/diagonal_movement.rs — инженер и инфильтратор проходят
  диагональный маршрут при занятой угловой клетке, без отката на центр и без
  отмены приказа (падает при возврате «клетки входа по пикселю»);
* max_app/tests/hd_presentation.rs::hd_power_generator_lights_follow_the_palette_cycles
  — HD-кадр генератора на повёрнутой палитре равен ×S-апскейлу 1:1 и меняется
  между кадрами цикла (падает при двойном повороте палитры — проверено мутацией);
* max_app/tests/exit_dialog.rs — Esc открывает окно, Enter = Cancel (default),
  Cancel возвращает в партию, Ok выходит в главное меню, симуляция под окном стоит.

## 2026-12-01 — бейдж драйвера под кнопкой `Computer` (Players, Ф1 ИИ-плагинов)

Осознанное порт-дополнение (`ai-plugin-design.md` §6.3, §7.1 п.5): под кнопкой
`Computer` слота на экране `Players` рисуется бейдж `builtin`/`plugin`, чтобы выбор
драйвера (правый клик) был виден **без** `--debug-text` и без логов. Арт `CHOSPLYR`
не менялся — дописана только короткая подпись в свободной полосе между рядами кнопок.

| Кадр | Дельта | Причина |
|---|---|---|
| `players.png` (корень, `sp-full/`, `production/`) | 205 px (0.067 %) | надпись `builtin` под кнопкой `Computer` слота GREEN |

Эталоны пересняты из `max-brh-qa/out/{visual-screens,sp-full,production}` (кадр
идентичен во всех трёх прогонах, sha256 `20703d03…`). Проверено
`qa_golden_check`: `players.png` — **0 px** во всех трёх наборах, остальные кадры не
затронуты. Baseline-дрейф `visual-screens/mission-select.png` (1.52 %) существует и
без этой правки (проверено прогоном на HEAD-версии `setup.rs`).

## 2026-12-01 — конец хода: юнит идёт по назначенному маршруту (A/B golden)

Исправление ядра (`GameState::task_events_pending`: часть предиката, отвечающая за движение
`Access_AreTaskEventsPending`, `access.cpp:2277-2279`) — поведение **не
визуальное**: меняется только сценарий, где у закрывающейся команды остался
неприменённый приказ движения. Прогон всех 24 `.qa`-сценариев — PASS.

Проверка отсутствия визуального дрейфа — A/B: тот же прогон на рабочем дереве с
откатом правки (`git stash push -- max-brh/crates/max_core/src/game.rs`).
`fix` против `no-fix` — **0 пикселей** на всех кадрах (`visual-screens`,
`save-load`, `allocate`; остальные 20 сценариев — 0 px против прежнего
`max-brh-qa/out/*`). Эталоны **не перепинивались**.

Три кадра отличаются от прежнего `max-brh-qa/out/*` по причинам, не связанным с
правкой (A/B = 0 px): `visual-screens/mission-select.png` (1.52 % — известный
baseline-дрейф, записан выше), `save-load/save-menu.png` (4.53 % — список
сейв-файлов каталога прогона), `allocate/mine-work-b.png` (1.02 % — фаза
анимации шахты). Известные pre-existing дрейфы (`sp-tb-turn1` 2.92 %,
`sp-full/game-moved|options`, `hs-2/*` 1.27–1.34 %, `ai-turn/*` 1.29–1.30 %,
`combat-tb/*` 1.00–1.01 %, `victory/victory-options` 1.81 %) не менялись.

## 2026-12-01 — дренаж конца хода (маршрут не сбрасывается), Shift-маршрут, рука над UI, атака своих

Четыре правки: три визуально-поведенческие (курсор над UI, Shift+клик, атака своего
юнита) и одна в ядре (ветка недоступной клетки `GroundPath::Execute` в дренаже
закрытия хода, `groundpath.cpp:415-423`). Подробности — в
`max-brh-docs/analysis/ai-port-status.md`, раздел 2026-12-01.

**Прогон всех 24 `.qa`-сценариев — PASS** (`max-brh-qa/out/*`, тот же драйвер
`qa_run`, что в `ci.sh`).

**A/B: правка против откатанного дерева** (`git stash push -- max-brh/crates/max_core/src
max-brh/crates/max_app/src` и повторный прогон всех 24 сценариев):

* кадров сгенерировано 257, **идентичных 257, отличающихся 0** — то есть ни курсор,
  ни Shift-маршрут, ни атака своих, ни дренаж не изменили ни одного пикселя в
  существующих сценариях;
* эталоны **не перепинивались**.

**Сверка с эталонами** (`qa_golden_check`, порог Δ>30 / 1.0 %): `visual-screens` —
все 20 кадров `0 пикселей`; `preferences` — 0.58–0.73 % (известный baseline-дрейф).
Остальные каталоги показывают те же значения, что записаны выше как pre-existing
baseline-дрейф (например `production/build-done` = 4408 px, `ai-turn/*` =
1.29–1.30 %, `combat-tb/*` = 1.00–1.01 %, `hs-2/*` = 1.27–1.34 %, `sp-tb-turn1` =
2.92 %, `sp-full/game-moved` = 2.52 %, `victory/victory-options` = 1.81 %); A/B
доказывает, что ни один из них не связан с этой правкой.

**CRC/пины.** Новых полей снапшота нет (флаг часов дренажа — вне снапшота,
как и `ClosingTurn`); `phase5_ai_determinism` (6 сценариев, digest'ы) и
`phase4_save` прошли без перепина. Полный прогон: 2371 тест
(`nextest -p max_core -p max_app --no-default-features`) — все зелёные.
