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
