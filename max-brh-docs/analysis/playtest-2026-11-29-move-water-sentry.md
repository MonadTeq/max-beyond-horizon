# Проверка ручного прогона 2026-11-29: диагональ, амфибии на воде, `sentry` в меню — **расхождений с оракулом нет**

Источник: три замечания ручного прогона владельца (1 — «расчётный шаг по диагонали стоит
1 скорость вместо 2», 2 — «движение амфибии по воде не дороже суши», 3 — «у небоевого
юнита есть пункт меню `sentry`»). Сверка — `max-cpp-port` (Оракул Klei) и
`max-original` / `max-original-dasm` (Оракул Interplay); оракулы не изменялись.

Формат: **Оракул** → **Расхождение** → **Исправление** → **Тест**.

**Итог по трём пунктам: код порта уже совпадает с оракулом; поведение не менялось, поэтому
CRC и golden не затронуты.** Вместо правок поведения добавлены четыре закрепляющих
регресс-теста (см. каждый пункт). Единственная правка в репозитории — эти тесты.

---

## 1. Диагональный шаг: списание скорости

**Оракул.** `Paths_CalculateStep` (`max-cpp-port/src/paths.cpp:292-374`) получает четверть-очки
`Access_IsAccessible` и сначала нормирует их: `normalized_cost = (cost + 3) / 4`
(`:328`) — то есть на обычной суше `cost = 4` стоит **1** очко движения. Диагональ
умножается **до** нормировки: `if (is_diagonal_step) cost = cost * 3 / 2;` (`:318-320`),
значит `4 → 6 → (6 + 3) / 4 = 2` очка. Остаток уходит в `move_fraction`
(`:322-328` и `:368`: `move_fraction = normalized_cost * 4 - cost`), поэтому шаги
диагонали чередуют 2 и 1 очка, а в среднем дают 1.5 — это и есть «диагональ дороже».

То же правило повторяют все потребители стоимости:

* `GroundPath::Execute` (`groundpath.cpp:317-329`): `cost = Access_IsAccessible(...)`,
  `is_diagonal_step = offset_x && offset_y` — из `DIRECTION_OFFSETS[angle]`, затем
  `Paths_CalculateStep`;
* `GroundPath::GetPosition` (`:118-127`) и `GetMovementCost` (`:196-203`) — `* 3 / 2`;
* `GroundPath::Draw` (`:486-492`) — предпросмотр маршрута платит так же;
* бюджет хода — `Access_IsWithinMovementRange` (`access.cpp:1355-1375`):
  `path->GetMovementCost(unit) < unit->speed * 4 + unit->move_fraction`.

`group_speed` списывается тем же `normalized_cost` и не опускается ниже 1
(`paths.cpp:334-336`, `:347-355`).

**Расхождение.** Нет. Порт повторяет каждую из этих точек:

* `max_core/src/unit_order.rs:1173-1247` (`paths_calculate_step`) — `cost * 3 / 2`
  (`:1194-1197`), `move_fraction` (`:1199-1203`, `:1243`), `(cost + 3) / 4` (`:1205`),
  ветка «не хватает скорости» (`:1207-1217`), `speed` (`:1225`), `group_speed`
  с ограничением снизу 1 (`:1227-1230`);
* `max_core/src/unit_order.rs:1638-1656` (`ground_path_execute`) — `is_diagonal_step`
  из `DIRECTION_OFFSETS` и вызов `paths_calculate_step`;
* `max_core/src/pathfinding.rs:590-592` (`ground_path_position`), `743-745` (стоимость
  шага в `A*`), `1097-1099` (`ground_path_movement_cost`),
  `max_core/src/unit_order.rs:1100-1108` (`path_markers` — маркеры хода);
* бюджет хода — `max_core/src/access.rs:2153-2179` (`is_within_movement_range`,
  порт `Access_IsWithinMovementRange`); та же формула
  `speed * 4 + move_fraction` в проверке шага при обходе направлений
  (`access.rs:1359`).

**Замер (не «на глаз»).** Регресс-тест проходит весь конвейер приказа
(`ORDER_MOVE` → запрос пути → `GroundPath::Execute` → пиксельный переход клетки):
танк со `speed = 6` после одной диагональной клетки имеет `speed = 4`
(**Δ = 2**, `move_fraction = 2`), после ортогональной — `speed = 5` (**Δ = 1**,
`move_fraction = 0`).

**Исправление.** Не требуется: изменение `* 3 / 2` на «×2 до нормировки» или отмена
множителя увело бы порт от `paths.cpp:318-320` (и сломало бы `group_speed`/бюджет,
которые считаются от того же `normalized_cost`).

**Тест.** `max_core/src/unit_order_tests.rs::a_diagonal_cell_costs_two_movement_points`,
`::an_orthogonal_cell_costs_one_movement_point`; ранее существовавшие
`paths_calculate_step_spends_speed`, `paths_calculate_step_cost_classes_and_fraction`,
`pathfinding_tests::ground_path_position_boundaries` остаются зелёными.

---

## 2. Амфибии: вход в воду дороже

**Оракул.** `Access_IsAccessible` (`max-cpp-port/src/access.cpp:107-257`), начало цикла:
`result = 4` (`:114`), затем штраф воды:

```c
if ((surface_type & SURFACE_TYPE_WATER) && (unit_flags & MOBILE_LAND_UNIT) && unit_type != SURVEYOR) {
    result = 4 + 8;          // access.cpp:119-121
}
```

То есть **12** четверть-очков = 3 очка движения за клетку воды (диагональ:
`12 * 3 / 2 = 18 → (18 + 3) / 4 = 5`). Бит `MOBILE_LAND_UNIT` есть и у амфибий
(у них `MOBILE_SEA_UNIT | MOBILE_LAND_UNIT`), поэтому штраф воды действует именно на них;
исключение — `SURVEYOR`: «Unlike most amphibious units, surveyors are just as fast on water
as on land» (`max-brh-docs/unit-name-review.md:62`, описание из `SC_UNITS`).

Обычный наземный юнит в воду не может вовсе: после штрафа срабатывает
`if (!(GetLandType() & surface_type)) result = 0;` (`access.cpp:247-249`), а `land_type`
наземных типов — `SURFACE_TYPE_LAND` (`PATCHES.RES:SC_UNITS`).

Карта стоимости ИИ (`AccessMap::Init`, `accessmap.cpp:383`) намеренно дешевле —
`water_value = 8`, отдельная величина того же правила (`surface_types & SURFACE_TYPE_LAND
&& unit_type != SURVEYOR`).

**Расхождение.** Нет: `max_core/src/access.rs:413-423` — `surface & SURFACE_TYPE_WATER != 0
&& (is_ground() || is_amphibious()) && unit_type != Surveyor → 4 + 8`; проверка
`land_type & surface == 0 → 0` (`:543-545`); `AccessMap` — `pathfinding.rs:335-341`
(`water_value = 8` для `land_type & SURFACE_TYPE_LAND`, кроме `SURVEYOR`).
Набор амфибий совпадает с `SC_UNITS`: `SCOUT`, `CONSTRCT`, `ENGINEER`, `SURVEYOR`,
`CLNTRANS` (`land_type = LAND|WATER|COAST`).

**Замер.** `Constructor`, `ArmouredPersonnelCarrier`, `Scout`, `Engineer` — 4 на суше и
**12** на воде; `Surveyor` — 4 на воде (исключение); `Tank` — 0 (не входит); `Corvette` — 4.

**Исправление.** Не требуется.

**Тест.** `max_core/src/access_tests.rs::amphibious_units_pay_the_water_surcharge`;
сквозная сверка правила уже есть в `max_core/tests/phase4_classification.rs:166-181`
(независимая формула для всех 93 типов) и в
`pathfinding_tests::access_cost_map_surface_classes` (`AccessMap`: 8 у амфибии, 4 у
`SURVEYOR`).

---

## 3. `sentry` в меню юнита

**Оракул.** `UnitsManager_Popup_InitCommons` (`max-cpp-port/src/units_manager.cpp:543-586`):

```c
if (unit->flags & SENTRY_UNIT) {                       // :570
    if (unit->GetUnitType() != COMMANDO) {             // :571
        if (unit->GetOrder() == ORDER_SENTRY)      { /* sentry, нажатый  */ }  // :572-574
        else if (unit->GetOrder() == ORDER_AWAIT)  { /* sentry, отжатый  */ }  // :575-577
    }
    UnitsManager_RegisterButton(..., _(2b7d) /* Done */, '9', ...);            // :580
}
```

Условие — **флаг `SENTRY_UNIT` (`0x04000000`) из `SC_UNITS`**, а не «есть атака»
(`weapon == 2`) и не род юнита: `language.json` подтверждает подписи
(`0cf6`/`524e` = `sentry`, `2b7d` = `Done`).

`PATCHES.RES:SC_UNITS` (данные Оракула Interplay, читаются `Units::LoadResource`)
даёт `SENTRY_UNIT` **всем мобильным типам** — включая небоевые `SURVEYOR`, `SPLYTRCK`,
`GOLDTRCK`, `ENGINEER`, `BULLDOZR`, `REPAIR`, `FUELTRCK`, а также `CONSTRCT`, `SCOUT`,
`CLNTRANS`, транспорты и авиацию, — и, кроме того, неподвижным турелям (`GUNTURRT`,
`ANTIAIR`, `ARTYTRRT`, `ANTIMSSL`) и минам (`LANDMINE`, `SEAMINE`). Флага нет у зданий
(`MININGST`, `RADAR`, `DEPOT`, `HANGAR`, `POWERSTN`, …): у них в меню нет ни `sentry`,
ни `Done`.

**Расхождение.** Нет: `max_app/src/unitmenu.rs:504-525` повторяет условие оракула
(`flags & SENTRY_UNIT`, исключение `Infiltrator` = `COMMANDO`, только
`Sentry`/`Await`, `Done` внутри того же `if`). Таблица флагов
`max_core/src/access.rs:125-312` сверена с `SC_UNITS` по всем 93 типам — все битовые
маски совпали (см. «Наблюдения»).

**Вывод.** Требование «пункт `sentry` только у боевых» **противоречит оракулу**
(и Klei, и данным Interplay): у небоевых мобильных юнитов приказ `sentry` штатный,
а `weapon == 2` — это `ATTRIB_ATTACK != 0` (`phase4_classification.rs:151-162`), другое
понятие. Такая правка убрала бы пункт у `SURVEYOR`/`SPLYTRCK`/`BUILDER` и добавила бы
его турелям не по флагу — то есть разошлась бы с оригиналом. **Не внедрялась.**

**Исправление.** Не требуется.

**Тест.** `max_app/src/unitmenu_tests.rs::sentry_item_follows_the_sentry_unit_flag`
(здание — нет `sentry`/`Done`; турель — есть; `SURVEYOR`, `SPLYTRCK`, `CONSTRCT`,
`ENGINEER`, `BULLDOZR`, `REPAIR`, `FUELTRCK` — есть; у танка пункт исчезает, как только
приказ перестаёт быть `AWAIT`/`SENTRY`).

---

## Валидация

* `cargo check --workspace` — **0**; `cargo check --workspace --no-default-features` — **0**.
* `cargo nextest run -p max_core -p max_app --no-default-features` — **2142 теста, 0 падений**
  (включая четыре новых).
* QA: `move-input` и `combat-tb` — **PASS** (`qa_run`, exit 0).
* Golden: `move-input` (7 кадров) и `combat-tb` (11 кадров) — **PASS**, дрейф 0.16–0.42 %
  (порог 1 %); перепин не понадобился, потому что поведение не менялось.
* CRC: не затронут — изменены только файлы тестов
  (`max_core/src/access_tests.rs`, `max_core/src/unit_order_tests.rs`,
  `max_app/src/unitmenu_tests.rs`).

## Наблюдения вне объёма (на решение владельца/аналитика)

1. **`sentry` для небоевых** — если владелец всё же хочет пункт «только у боевых», это
   осознанное отклонение от оракула (Interplay `SC_UNITS` + Klei), а не исправление
   дефекта: нужно решение владельца, после которого меняются `unitmenu.rs` и golden
   `unit-menu`.
2. **`land_type` не-юнитов.** В порте у 12 типов (5 взрывов, снаряды `ROCKET`/`TORPEDO`/
   `ALNMISSL`/`ALNTBALL`/`ALNABALL`, `RKTSMOKE`, `TRPBUBLE`) `land_type = 0x0`, а в
   `SC_UNITS` — `SURFACE_TYPE_ALL` (`0xF`). Влияния на игру нет: наземную проходимость
   этих типов никто не запрашивает (они летят по `AirPath` либо неподвижны), но
   расхождение с данными оракула формально есть — решение о выравнивании за аналитиком.
