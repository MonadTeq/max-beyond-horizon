# SENTRY и MANUAL — полный разбор механик оригинала

Версия 0.1 (Аналитик) · 2026-11-29. Источники: Klei (код), Interplay (SC_UNITS/SC_ATTRI, строки бинарника, readme).

## A. SENTRY

### Что делает приказ сам по себе
`ORDER_SENTRY` → `ProcessOrderSentry` (units_manager.cpp:3029) — **только анимация**. Ни движения, ни скана, ни выстрела. Отличие от Await: Await каждый кадр вызывает `PerformAutoSurvey` + `Animate` (:2606), sentry — только `Animate` → **на sentry авто-разведка отключена**.

### Реакционный огонь — отдельная машина
`CheckReaction` (units_manager.cpp:4709): гейты — `shots > 0` (первый и главный), не в delayed, враг в range, валидная цель, `ShouldAttack`. `ShouldAttack` (:4623):
- **TurnBased ИЛИ ORDER_SENTRY** → атаковать (:4653-4654);
- иначе (SimMoves, не sentry) → только **ответный** огонь: `unit2->shots > 0 && !disabled_reaction_fire` (:4660-4691) — здесь живёт Manual.

### Sentry vs Await vs Idle
| | Await | Sentry | Idle |
|---|---|---|---|
| Покадрово | AutoSurvey+Animate | только Animate | ничего |
| Авто-огонь SimMoves | нет (только ответный) | **да** (любой видимый в радиусе) | нет |
| Пошагово | стреляет (как все) | то же | нет |
| Tab-выбор | да | **пропускается** | пропускается |

### Кто может (и зачем небоевым)
Пункт — по флагу `SENTRY_UNIT` (0x04000000) из `SC_UNITS`: есть у **всех мобильных** (включая небоевых), турелей, мин; нет у зданий. Меню оружие НЕ проверяет.

**Ответ «зачем небоевым»:** это штатное поведение оригинала, не дефект:
1. Флаг — класс юнита (меню/поведение), не «есть оружие»; Interplay дала его всем мобильным.
2. Огня не будет никогда: гейт `shots > 0` в `CheckReaction` (:4712); у небоевых shots=0.
3. Польза для небоевых: «заморозить» юнита без авто-разведки, исключить из Tab, отдать AI-задачам (`Task_IsReadyToTakeOrders`).
4. У МИН sentry = состояние «взведена» (`Access_GetEnemyMineOnSentry`, access.cpp:2042).

## B. MANUAL
- Пункт только в SimMoves, `ammo > 0`, не диверсант (units_manager.cpp:544-548).
- Клик: toggle `disabled_reaction_fire`; **если юнит на sentry — переводит в AWAIT** (:536-538).
- Единственное боевое чтение: SimMoves-ветка `ShouldAttack` (:4660) — отключает только автОТВЕТНЫЙ огонь. Движение/явные атаки/курсор не затрагиваются.

## C. Связь
Взаимоисключающие режимы по построению UI: Manual снимает sentry; sentry-клик сбрасывает manual (:390), auto_survey (:391), путь (:389).

## D. Порт: реализовано / расходится
**Реализовано:** приказ/обработчик, вся реакционная машина, поле+сеть P1, меню обоих пунктов, флаги 93/93.

**Расхождения (требуют решения):**
1. Manual на sentry-юните: C++ снимает sentry→AWAIT; порт сохраняет приказ (флаг инертен — ветка sentry раньше проверки manual).
2. Sentry-клик не сбрасывает manual/auto_survey/путь (C++ сбрасывает).
3. Осознанное отклонение владельца (задокументировано): Manual переводит клик вооружённого самолёта в «зависание».

**Статус 2026-11-29 (Разработчик): п. 1–2 закрыты, п. 3 — без изменений.**
`Manual` на sentry-юните теперь переводит приказ в `AWAIT`/`EXECUTING_ORDER`
одним тогглом флага (`max_app::App::activate_unit_menu_item`); sentry-клик
сбрасывает `disabled_reaction_fire`, `auto_survey` и путь — `unit.path = nullptr`
уходит пакетом 38 (как `Remote_SendNetPacket_38`, `units_manager.cpp:394`), флаг и
приказ — пакетом 08. Пакет 08 собирается процессором **по новому приказу**
(`Remote_Init`, `remote.cpp:661-724`; `unitmenu::order_with_reaction_fire`):
P1 для `SENTRY`, P3 для `AWAIT` — иначе ядро отвергает его как malformed
(`events::apply_packet_08`). Регресс-тесты:
`max_app/tests/unit_menu_actions.rs::{manual_item_leaves_sentry_for_await_and_toggles_the_flag, sentry_item_clears_the_manual_flag_auto_survey_and_the_route}`,
unit — `unitmenu::tests::reaction_fire_order_matches_the_processor_of_the_new_order`.
CRC/дайджесты не изменились (AI-сценарии меню не открывают): 2145 тестов
зелёные, `unit-menu.qa` + golden PASS.
