# Сводный отчёт о пробелах: открытые баги и нереализованное vs оригинал

Дата среза: 2026-12-05. Автор: Аналитик (DeepSeek v4 Pro). Назначение: единая
сводка того, что осталось по проблемам и что не реализовано по сравнению с
оригиналом, с источниками. Статусы: **открыто** / **в очереди** / **требует
repro** / **решение владельца**.

Источники: [qa-backlog](../../max-brh-qa/plans/qa-backlog.md),
[golden-triage](../../max-brh-qa/plans/golden-triage.md),
[test-optimization](../../max-brh-qa/plans/test-optimization.md),
[ai-port-status](ai-port-status.md),
[ai-plugin-design](../architecture/ai-plugin-design.md),
[PLAN](../PLAN.md),
[hd-art-production](../development/hd-art-production.md),
[remaster-hd](../development/remaster-hd.md),
[distro-installers](../development/distro-installers.md),
[release-checklist](../development/release-checklist.md),
[Hotkeys](../../max-brh-wiki/Hotkeys.md), альманахи
[AI](../../max-brh-wiki/Almanac-AI.md),
[Арт](../../max-brh-wiki/Almanac-ArtRemaster.md),
[Релиз](../../max-brh-wiki/Almanac-Release.md),
[Тестирование](../../max-brh-wiki/Almanac-Testing.md) и свежие анализы:
[mechanics-coast-shot-splash](mechanics-coast-shot-splash.md),
[turn24-attack-hang](turn24-attack-hang.md),
[tape-factory-anims](tape-factory-anims.md),
[glow-clan-landing](glow-clan-landing.md),
[bloom-design](../development/bloom-design.md) §7.

---

## 1. Открытые баги

### 1.1 Backlog (qa-backlog.md)

| # | Дефект | Приоритет | Статус |
|---|---|---|---|
| 1 | Выключенные заводы всё равно расходуют RAW | ВАЖНО | **открыто** |
| 2 | Юнит не перемещается по маршруту в конце хода | ВАЖНО | **требует repro**: дренаж конца хода реализован и протестирован ([ai-port-status](ai-port-status.md) «2026-12-01»), но владелец (2026-12-02) всё ещё видит симптом; нужны тип юнита, куда клик, момент End Turn, был ли Shift |
| 3 | Shift+клик (прокладка маршрута без движения) не работает | ВАЖНО | **требует repro**: реализация 2026-12-01 есть (`hud::build_route_plot_order`, тесты), владелец фиксирует «не исправлено»; симптом не уточнён (маршрут не рисуется / юнит идёт / курсор не меняется) |
| 4 | QA-SOAK-CLOSE-HANG: ход встроенного ИИ не закрывается в soak-сцене | БЛОКЕР | **открыто**: тесты `#[ignore]`, soak в карантине; ход упирается в 12 000 тиков, `end_turn_retry_counter` растёт ~8/1000 тиков. Вероятный корень — [turn24-attack-hang](turn24-attack-hang.md) (кандидаты №8/№9: замороженная чужая ракета + клаузы дренажа); развилка для владельца — там же §3.3 |
| 5 | Нет кружочков survey-разведки на клетках | ВАЖНО | **открыто** |

### 1.2 Свежие наблюдения владельца

| Симптом | Статус | Где зафиксировано |
|---|---|---|
| Побережье: «танки ездят по побережью» | **требует repro**: код, данные и тесты совпадают с оракулом (только типы с битом `COAST` входят); симптом противоречит коду; нужны карта/тип/клетка | [mechanics-coast-shot-splash](mechanics-coast-shot-splash.md) §1.5–1.6; [ai-port-status](ai-port-status.md) «2026-12-04 (вечер, 3)» |
| Сплэш: «MissileCrawler повреждает несколько юнитов» | **требует repro**: радиус 2 есть только у `ROCKTLCH`, `MISSLLCH` — точечный; данные/тесты зелёные; нужен сценарий | [mechanics-coast-shot-splash](mechanics-coast-shot-splash.md) §3.3–3.4 |
| `combat-tb.qa`: `assert screen=GameOver` | **открыто** (pre-existing): армия ИИ (решение владельца 2026-12-03) уничтожает три юнита сценария; FAIL и на HEAD | [golden-triage](../../max-brh-qa/plans/golden-triage.md) «2026-12-05» |
| `victory.qa`: `assert victory` | **открыто** (pre-existing): поражение по worth (ИИ 263 vs RED 83) | [golden-triage](../../max-brh-qa/plans/golden-triage.md) «2026-12-05» |
| `production.qa`: `hint` на 11-м ходу («Begin turn 11.» вместо «A new Training Hall…») | **открыто** (pre-existing) | [golden-triage](../../max-brh-qa/plans/golden-triage.md) «2026-12-05» |
| soak: ИИ-ход не закрывается | см. QA-SOAK-CLOSE-HANG (§1.1) | [qa-backlog](../../max-brh-qa/plans/qa-backlog.md) §5 |
| Юнит с маршрутом не идёт в конце хода | см. §1.1 п. 2 | [qa-backlog](../../max-brh-qa/plans/qa-backlog.md) |
| Shift-маршрут не работает | см. §1.1 п. 3 | [qa-backlog](../../max-brh-qa/plans/qa-backlog.md) |
| «На 24-м ходу ходы перестали передаваться» и «ATTACKING без выстрела» | **открыто**: анализ готов, вероятный общий корень (замороженная чужая ракета реакции + клауза «выстрелит на следующем проходе» без ворота частиц); исправление не зафиксировано; развилка владельца | [turn24-attack-hang](turn24-attack-hang.md) §3.1–3.3 |
| Площадка остаётся при гибели строителя; «синий дым»; завод без сырья выглядит работающим | «синий дым» **закрыт** (`f03059bc`, ссылка в [glow-clan-landing](glow-clan-landing.md)); два других — **открыто**, правки описаны | [tape-factory-anims](tape-factory-anims.md) §0 |

Скорость за выстрел из того же блока — **реализована** 2026-12-04 (порт
`unitinfo.cpp:4195-4211`, перепин `combat-tb`/`missile-line`):
[ai-port-status](ai-port-status.md) «2026-12-04 (вечер, 3)».

---

## 2. Не реализовано vs оригинал (движок/ИИ)

### 2.1 Клавиатура и управление (каталог [Hotkeys](../../max-brh-wiki/Hotkeys.md))

| Пункт | Статус |
|---|---|
| `F1` — центрировать/выделить замеченного врага («tagged»-юнита в порте нет, F-клавиши не входят в `Key`) | **в очереди**: F1-фокус — решение владельца 2026-12-05 |
| `F5`–`F8` — переход к сохранённой позиции экрана; `Alt+F5`–`Alt+F8` — сохранить | **открыто** |
| Стрелки `←→↑↓` — пошаговая прокрутка карты (есть только автопрокрутка у края) | **открыто** |
| `Shift+Done` — возобновление отложенных атак | **открыто** |
| Demo/debug-клавиши (`Space` в demo, `Alt+Z/F3/T/D/F2`, `Ctrl+F2/F3/1..7`, QuickBuild, `Alt+C` PCX-скриншот) — отсутствуют вместе с debug-режимом | **открыто** |
| Мини-карта: клик центрирует камеру — **сделано** ([visual-1to1-status](visual-1to1-status.md) §49.3); панорама по зажатой ЛКМ — **открыто** (симптом уточнить) | **требует repro** |

### 2.2 Порт ИИ (осознанные отклонения, [ai-port-status](ai-port-status.md), [Almanac-AI](../../max-brh-wiki/Almanac-AI.md) §8)

| Пункт | Статус |
|---|---|
| `TransporterMap` (марш/перевозка): точка остановки транспорта — ближайшая проходимая клетка, а не клетка `TransporterMap` | **открыто** (осознанное отклонение, дозакрывается при необходимости) |
| Полный `AiAttack_EvaluateAssault`, слияние атак (`CopyTargets`); `TaskSupportAttack` при >5 вторичных целей не создаётся; `attack_zone_reached` = лидер в пределах дальности | **открыто** (осознанное отклонение) |
| P7-разметка площадок: `FindSiteForRadar`/`FindDefenseSite`/коннекторы не портированы; площадки ищет `find_build_site` (AccessMap P5/P7) | **открыто** (осознанное отклонение, A.3) |
| Спиральные курсоры `TaskSearchDestination` (C++) заменены кольцевым обходом Чебышёва | **открыто** (осознанное отклонение, A.6; набор кандидатов и порядок по радиусу те же) |
| `AIRTRANS` не используется потоком переправы (в C++ предпочтителен, если построен) | **открыто** |
| При занятой клетке высадки — соседняя свободная (в C++ `AiPlayer::ClearZone`) | **открыто** |
| Пре-деплойный хук драйверов: `DriverPhase::Deploy` объявлен, но хост не доставляет; `ChooseInitialUpgrades`/закупки для внешних драйверов — отдельная задача (пока все компьютерные слоты закупаются по оракулу до первого обращения к драйверу) | **открыто**: [ai-plugin-design](../architecture/ai-plugin-design.md) §4.1; [ai-port-status](ai-port-status.md) «2026-12-03» |
| Soak-дефект builtin end-turn (ход не закрывается) | **открыто** — см. §1.1 QA-SOAK-CLOSE-HANG |
| C++-кламп окна ИИ-хода `max(endturn, 45)` не перенесён: порт берёт `settings["endturn"]` как есть (`0` = без окна), ход ИИ в TB упирается в `LOCAL_AI_TICK_LIMIT` 12 000 тиков | **решение владельца**: [ai-port-status](ai-port-status.md) «2026-12-03», наблюдение «длина ИИ-хода выросла» |

### 2.3 Функциональные пробелы (не портировано)

| Пробел | Статус |
|---|---|
| Кампания + одиночные миссии (сценарии) | **открыто**: план [campaign-missions](../development/campaign-missions.md) (4 этапа); [qa-backlog](../../max-brh-qa/plans/qa-backlog.md) §4 |
| Загрузка/сохранение (UI): бэкенд V70 есть, UI в партии и запись полного V70-сейва не портированы | **открыто**: [qa-backlog](../../max-brh-qa/plans/qa-backlog.md) §4 |
| P2P/host UI (Host/Join Network Game) | **открыто**: отложен «в самый последний момент»; [PLAN](../PLAN.md) §8 |
| Режим хоста (P2P) из оригинала (миграция по `sequence number`, кворум, split-brain) | **открыто**: отдельная задача; [PLAN](../PLAN.md) §2 |
| Спектатор (нужна серверная поддержка `TEAM_TYPE_SPECTATOR`) | **открыто**: [release-checklist](../development/release-checklist.md) §1.1.0 «Остаточные ограничения» |

---

## 3. Графика / ремастер

| Пункт | Статус | Где |
|---|---|---|
| Фаза 3 «хром + фоны: AI + приёмка» (полный AI-хром) | **открыто**: хром в банке — identity/xBRZ; AI принят только для 81 крупной картинки меню (гибрид, решение 2026-12-01) | [hd-art-production](../development/hd-art-production.md) §Фазы 3–5; [Almanac-ArtRemaster](../../max-brh-wiki/Almanac-ArtRemaster.md) §6.3 |
| Фаза 4 «UI/иконки руками» (40–70 ч ручной работы) | **открыто**: мелкие 455 картинок — xBRZ; ручная работа не выполнялась | [hd-art-production](../development/hd-art-production.md) §Порядок |
| Фаза 5 «шрифты» | identity-атлас **готов** (R6); опциональная полировка 8–16 ч — **не выполнялась** | [hd-art-production](../development/hd-art-production.md) §Порядок |
| Портреты: каталог выгружен (70 `P_*` + 70 FLC / 1085 кадров), подмена в клиент **не подключена**; ремастер владельца по тегам `unit_portrait_*` | **в очереди** (владелец) | [hd-art-production](../development/hd-art-production.md) §Фаза 4; [Almanac-ArtRemaster](../../max-brh-wiki/Almanac-ArtRemaster.md) §6.5 |
| Хром в матче не подменяется: интерфейс партии — точный nearest `×S`; гибридный банк применяется только к меню/диалогам (ревью владельца 2026-12-01) | осознанное решение, **в очереди** на будущий пересмотр | [Almanac-ArtRemaster](../../max-brh-wiki/Almanac-ArtRemaster.md) §6.3 |
| Bloom (мягкое свечение огней заводов) | дизайн готов, реализация **не начата**; развилки §7 решены владельцем 2026-12-05 → **в очереди** (см. §5) | [bloom-design](../development/bloom-design.md) §7 |
| AI-эксперименты: спрайты — **xBRZ 1.8** (решение после свипа), портретный AI-эксперимент **отклонён**, UI-гибрид — крупные AI + мелкие xBRZ | принято/отклонено, зафиксировано | [hd-art-production](../development/hd-art-production.md) §Фаза 4; [ai-experiment-upscayl](../development/ai-experiment-upscayl.md) |
| Тайлы: `xbrz-locked` в банке принят; AI-эксперимент по картам (листы → Real-ESRGAN anime) — открытое решение | **решение владельца** | [hd-art-production](../development/hd-art-production.md) §Фаза 2 |
| GPU-реколор (`IndexPaletteLut` сейчас на CPU) и сырой GPU-бэкенд (wgpu/glow) | **открыто**: отдельные фазы после R7 | [Almanac-ArtRemaster](../../max-brh-wiki/Almanac-ArtRemaster.md) §2 |
| Живые проверки 150 % DPI и 4K | **открыто** («не проверено, риск») | [PLAN](../PLAN.md) §1.4.2 |
| Панорама звука (`GetPanning`) не моделируется | **открыто** (мелочь) | [visual-1to1-status](visual-1to1-status.md) §«Отличия и ограничения», [CHANGELOG](../../CHANGELOG.md) [Unreleased] |

---

## 4. Релиз / дистрибуция

**Готово (этапы 4–5):** NSIS-установщик Windows (`build-installer.ps1`, гейт G3);
Linux tar.xz + AppImage (`build-distro.sh`, `gate-g4.sh`); конвейер
`.github/workflows/release.yml` (`inventory → windows/linux → publish`,
гейты G1/G3/G4/G5.1/G5.2). Источники: [distro-installers](../development/distro-installers.md)
§F, [release-checklist](../development/release-checklist.md) §0.1.28a,
[Almanac-Release](../../max-brh-wiki/Almanac-Release.md).

**Осталось до выпуска 0.1.28a** (чек-лист [release-checklist](../development/release-checklist.md) §0.1.28a):

- версии синхронизированы и `CHANGELOG [0.1.28a]` готовы — остальное по процедуре:
  зелёная регрессия (`ci.yml` + `ci.sh` стадии 1–4) на коммите тега, оракулы не
  тронуты, чистое дерево (G5.2), аннотированный тег `v0.1.28a`, все джобы зелёные,
  релиз опубликован (`prerelease`) со свидетельствами G1/G3/G4/G5.1;
- **подпись не включена** — заглушка TODO (решение владельца D4); до него релиз
  публикуется неподписанным, целостность — `SHA256SUMS`;
- известные ручные действия при будущем bump: дублирующие версии-константы
  (`stage.ps1`, `test-g3.ps1`, тег образа `build-linux-distro.ps1`).

**Блокеры до релиза:** дефект QA-SOAK-CLOSE-HANG (решение владельца: релиз
блокирует **дефект**, а не долгий тест — [test-optimization](../../max-brh-qa/plans/test-optimization.md)
§6.4) и критерий закрытия прогона: нет открытых БЛОКЕРов, ВАЖНО — исправлены
или приняты в backlog ([qa-backlog](../../max-brh-qa/plans/qa-backlog.md) §«Критерий закрытия прогона»).

---

## 5. Решения владельца в ожидании (сводно)

### 5.1 Решены 2026-12-05 → «поставлено в очередь»

- bloom **on по умолчанию**; эмиссив-набор **огонь + бирюза**; **взрывы/выстрелы**
  входят в bloom; **топливо-свечение** — [bloom-design](../development/bloom-design.md) §7;
- **F1-фокус** (центрировать/выделить врага) и **фокус выбора в конце хода** —
  решение владельца 2026-12-05 (каталог [Hotkeys](../../max-brh-wiki/Hotkeys.md) §5.2).

### 5.2 Ожидают решения владельца

| Вопрос | Где |
|---|---|
| Развилка по кандидату №8 (зависание закрытия хода): (1) не замораживать чужие частицы — рекомендация Аналитика; (2) зеркалить ворот частиц в предикате (отклонение от «залп в одном ходу»); (3) ограничить реакции своей командой | [turn24-attack-hang](turn24-attack-hang.md) §3.3 |
| Применять ли C++-кламп окна ИИ-хода `max(endturn, 45)` (сейчас `endturn=0` = без окна, ход ИИ до 12 000 тиков) | [ai-port-status](ai-port-status.md) «2026-12-03» |
| Миграция встроенного `AiPlayer` на командный канал (рекомендация «(a) + лёгкая часть (c)» выполнена; полная миграция — только по триггерам) | [ai-plugin-design](../architecture/ai-plugin-design.md) §9.0 п.5, §9.5 |
| UI-путь выбора драйверов в меню: цикл `builtin ⇄ scripted ⇄ bt-tree`, регистрация `llm.*` (бейдж/провайдер/модель) | [ai-plugin-design](../architecture/ai-plugin-design.md) §7.2–7.3 |
| Nightly-runner (self-hosted 8+ ядер с данными vs `ubuntu-latest`); порог CI «≤8 мин/2 vCPU vs ≤10 мин/4 vCPU»; пороги M1–M5 для bt-сеток; судьба `baseline_vs_builtin`/`strategy_matrix` | [test-optimization](../../max-brh-qa/plans/test-optimization.md) §8 |
| Подпись релиза (D4): пока заглушка TODO, релиз публикуется неподписанным | [distro-installers](../development/distro-installers.md) §E/F |
| AI-эксперимент по тайлам (листы → Real-ESRGAN anime → приёмка → freeze) | [hd-art-production](../development/hd-art-production.md) §Фаза 2 |
| Ручной прогон «человек ↔ LLM до победы/поражения» на реальном провайдере (нужен endpoint/ключ; гейты идут на mock) | [ai-plugin-design](../architecture/ai-plugin-design.md) §7.3 |
| Детерминизм ИИ бит-в-бит: по [PLAN](../PLAN.md) §1.2.1 зафиксировано «та же стратегия, другой seed-путь»; в [ai-port-status](ai-port-status.md) «Открытые вопросы» помечен открытым — свести в одном месте | [PLAN](../PLAN.md), [ai-port-status](ai-port-status.md) |
| Repro побережья/сплэша от владельца (планета, тип юнита, клетка/цель) | [mechanics-coast-shot-splash](mechanics-coast-shot-splash.md) §1.6/§3.4 |

---

## 6. Итог-таблица

| Проблема | Статус | Где зафиксировано |
|---|---|---|
| Выключенные заводы расходуют RAW | открыто | [qa-backlog](../../max-brh-qa/plans/qa-backlog.md) §1 |
| Юнит не идёт по маршруту в конце хода | требует repro | [qa-backlog](../../max-brh-qa/plans/qa-backlog.md) §2 |
| Shift+клик не прокладывает маршрут | требует repro | [qa-backlog](../../max-brh-qa/plans/qa-backlog.md) §2 |
| QA-SOAK-CLOSE-HANG (builtin end-turn) | открыто (блокер) | [qa-backlog](../../max-brh-qa/plans/qa-backlog.md) §2/§5, [turn24-attack-hang](turn24-attack-hang.md) §3.3 |
| Кружочки survey-разведки | открыто | [qa-backlog](../../max-brh-qa/plans/qa-backlog.md) §3 |
| Побережье: танки на побережье | требует repro | [mechanics-coast-shot-splash](mechanics-coast-shot-splash.md) §1.5 |
| Сплэш: MissileCrawler по площади | требует repro | [mechanics-coast-shot-splash](mechanics-coast-shot-splash.md) §3.3 |
| `combat-tb.qa` GameOver | открыто (pre-existing) | [golden-triage](../../max-brh-qa/plans/golden-triage.md) «2026-12-05» |
| `victory.qa` (поражение по worth) | открыто (pre-existing) | [golden-triage](../../max-brh-qa/plans/golden-triage.md) «2026-12-05» |
| `production.qa` hint (11-й ход) | открыто (pre-existing) | [golden-triage](../../max-brh-qa/plans/golden-triage.md) «2026-12-05» |
| Turn 24: ходы не передаются / ATTACKING без выстрела | открыто, решение владельца по развилке | [turn24-attack-hang](turn24-attack-hang.md) §3 |
| Площадка при гибели строителя; кадр завода без сырья | открыто (правки описаны) | [tape-factory-anims](tape-factory-anims.md) §0 |
| F1 — фокус на замеченном враге | в очереди (решено 2026-12-05) | [Hotkeys](../../max-brh-wiki/Hotkeys.md) §5.2 |
| F5–F8 / Alt+F5–F8 — позиции экрана | открыто | [Hotkeys](../../max-brh-wiki/Hotkeys.md) §5.2 |
| Стрелки — прокрутка карты | открыто | [Hotkeys](../../max-brh-wiki/Hotkeys.md) §5.2 |
| Shift+Done — возобновление отложенных атак | открыто | [Hotkeys](../../max-brh-wiki/Hotkeys.md) §5.2 |
| Demo/debug-клавиши и debug-режим | открыто | [Hotkeys](../../max-brh-wiki/Hotkeys.md) §5.2 |
| Мини-карта: панорама по зажатой ЛКМ | требует repro | [Hotkeys](../../max-brh-wiki/Hotkeys.md) §5.2 (клик-центрирование сделано: [visual-1to1-status](visual-1to1-status.md) §49.3) |
| `TransporterMap` в переправе | открыто (осознанно) | [ai-port-status](ai-port-status.md) A.6 |
| Полный `EvaluateAssault`, `CopyTargets`, `TaskSupportAttack` | открыто (осознанно) | [ai-port-status](ai-port-status.md) A.4 |
| P7-разметка площадок (`FindSiteForRadar`/`FindDefenseSite`/коннекторы) | открыто (осознанно) | [ai-port-status](ai-port-status.md) A.3 |
| Спиральный поиск C++ vs Чебышёв-кольца | открыто (осознанно) | [ai-port-status](ai-port-status.md) A.6 |
| Пре-деплойный хук драйверов / `ChooseInitialUpgrades` для внешних драйверов | открыто (отдельная задача) | [ai-plugin-design](../architecture/ai-plugin-design.md) §4.1, [ai-port-status](ai-port-status.md) «2026-12-03» |
| C++-кламп окна ИИ-хода `max(endturn,45)` | решение владельца | [ai-port-status](ai-port-status.md) «2026-12-03» |
| Кампания/миссии, save/load UI, P2P/host UI, спектатор | открыто | [qa-backlog](../../max-brh-qa/plans/qa-backlog.md) §4, [PLAN](../PLAN.md) §8 |
| Фаза 3: полный AI-хром | открыто | [hd-art-production](../development/hd-art-production.md) |
| Фаза 4: иконки руками | открыто | [hd-art-production](../development/hd-art-production.md) |
| Фаза 5: полировка шрифтов | открыто (identity готов) | [hd-art-production](../development/hd-art-production.md) |
| Портреты: подмена в клиенте, ремастер владельца по тегам | в очереди (владелец) | [Almanac-ArtRemaster](../../max-brh-wiki/Almanac-ArtRemaster.md) §6.5 |
| Хром в матче не подменяется (гибрид — только меню) | в очереди (осознанно) | [Almanac-ArtRemaster](../../max-brh-wiki/Almanac-ArtRemaster.md) §6.3 |
| Bloom: реализация (дефолт on, огонь+бирюза, взрывы/выстрелы, топливо) | в очереди (решено 2026-12-05) | [bloom-design](../development/bloom-design.md) §7 |
| Фокус выбора в конце хода | в очереди (решено 2026-12-05) | решение владельца 2026-12-05 |
| AI-эксперименты: спрайты xBRZ, портреты отклонены, UI-гибрид | решено (зафиксировано) | [hd-art-production](../development/hd-art-production.md), [ai-experiment-upscayl](../development/ai-experiment-upscayl.md) |
| AI-эксперимент по тайлам (Real-ESRGAN anime) | решение владельца | [hd-art-production](../development/hd-art-production.md) §Фаза 2 |
| GPU-реколор / GPU-бэкенд (после R7) | открыто (план) | [Almanac-ArtRemaster](../../max-brh-wiki/Almanac-ArtRemaster.md) §2 |
| 150 % DPI / 4K — живые проверки | открыто (риск) | [PLAN](../PLAN.md) §1.4.2 |
| Панорама звука (`GetPanning`) | открыто (мелочь) | [visual-1to1-status](visual-1to1-status.md), [CHANGELOG](../../CHANGELOG.md) [Unreleased] |
| Релиз 0.1.28a: тег/прогон/публикация | открыто (процедура готова) | [release-checklist](../development/release-checklist.md) §0.1.28a |
| Подпись релиза (D4) | решение владельца | [distro-installers](../development/distro-installers.md) §E |
| UI-путь выбора BT/LLM-драйверов | решение владельца | [ai-plugin-design](../architecture/ai-plugin-design.md) §7.2–7.3 |
| Nightly-runner / порог CI / M1–M5 / исторические сетки | решение владельца | [test-optimization](../../max-brh-qa/plans/test-optimization.md) §8 |
| Миграция `AiPlayer` на командный канал | решение владельца (отложено по триггерам) | [ai-plugin-design](../architecture/ai-plugin-design.md) §9.5 |
| Ручной прогон человек↔LLM на реальном провайдере | открыто (нужен endpoint/ключ) | [ai-plugin-design](../architecture/ai-plugin-design.md) §7.3 |
