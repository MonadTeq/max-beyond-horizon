# База для обучения скриптового ИИ: практики игры, стратегии оригинала, Чебышёв-эвристики, харнесс

Источник для Разработчика (v4 Flash). Подготовлено Аналитиком (2026-12-02).

**Назначение.** Материал для «натаскивания» скриптового ИИ (дерева решений) на
базовые практики игры. Дерево работает по **метрике Чебышёва** (шахматная
метрика): все предложенные в §3 оценки используют только кольца
max(|dx|, |dy|). Ссылки `файл:строка` — на текущее состояние репозитория;
`max-brh/…` — порт (max_core и драйверы), `max-cpp-port/…` — Оракул Klei.

**Каноническая база:** [`PLAN.md`](../../PLAN.md) §1.2.1,
[`domain-map.md`](../../domain-map.md), [`glossary.md`](../../glossary.md),
[`analysis/ai-port-status.md`](../analysis/ai-port-status.md),
[`architecture/ai-plugin-design.md`](../architecture/ai-plugin-design.md).

**Терминология.** Имена юнитов — DSL (`UnitType`) из domain-map.md; при первом
упоминании в скобках даётся исходный C++-токен. Ресурсы — по глоссарию: raw
(сырьё), fuel (топливо), gold (золото/руда), power (энергия), workers
(рабочие), credits (кредиты казны).

**Уровень доверия.** Факты о встроенном ИИ — порт 1:1 фаз A.1–A.6
(`ai-port-status.md:14-28`, `:343-365`). Места, где порт осознанно отклоняется
от оракула, помечены «отклонение порта». Предложенные в §3 веса-константы —
**данные дерева, не канон** (аналог весов демо-дерева, см. §3.1).

---

## 1. Базовые практики игры (по оракулу и порту)

### 1.1 Экономика: цепочка «шахта → энергия → завод»

Ставки — единый источник `victory.rs` (порт `cargo.cpp`):

| Ресурс | Производитель | Потребитель | Ставка |
|---|---|---|---|
| raw | шахта (`MININGST`) по аллокации | заводы 3/ход (скорость ×1), строители 2/ход, `TRAINHAL` 1/ход | `max-brh/crates/max_core/src/victory.rs:582-598` |
| fuel | шахта по аллокации | `POWERSTN` 6/ход, `POWGEN` 2/ход | `victory.rs:601-607` |
| gold | шахта по аллокации | `COMMTWR` 5/ход → credits | `victory.rs:637-641` |
| power | `POWERSTN` +6, `POWGEN` +1 | каждый завод/`RESEARCH`/`GREENHSE`/`COMMTWR`/`MININGST` −1 | `victory.rs:610-625` |
| workers | `HABITAT` +3 | `TRAINHAL`/`GREENHSE`/`RESEARCH` −1 | `victory.rs:628-634` |

**Правила практики** (что обязано уметь дерево):

1. **Шахта первична.** Без `MININGST` нет ни сырья, ни топлива, ни золота.
   `UnitsManager_SetInitialMining` выдаёт свежепостроенной шахте стартовую
   аллокацию и `POWER_ON` (`ai-port-status.md:453-461`). Аллокация шахты —
   тройка raw/fuel/gold (`total_mining`, плановый потолок ИИ — 16 на шахту),
   и добыча идёт по ней каждый ход.
2. **Энергия — узкое место.** Экономика включает станции по формуле
   «станций = (спрос + 3) / 6» (первый этап планирования, порт
   `max-brh/crates/max_core/src/power.rs:420-458`): при спросе меньше 3 ни одна
   `POWERSTN` не включается, базу несут генераторы (`POWGEN`: 2 fuel → 1 power)
   либо ничто. Один исследовательский центр + шахта (спрос 2) обслуживаются
   тремя генераторами (`max-brh/crates/max_core/tests/support/phase5.rs:278-286`).
   Без положительного баланса топлива генераторы не запускаются вовсе.
3. **Завод платит из комплекса.** `TaskCreateUnit::WaitForMaterials` — порог
   10 единиц raw в комплексе завода (`max-brh/crates/max_core/src/ai/tasks/create.rs:156-167`);
   производственный бросок ИИ дополнительно требует raw > 10 и fuel > 10
   (`max-brh/crates/max_core/src/ai/tasks/build.rs:1101-1108`).
4. **Строитель платит из собственного груза.** `CheckMaterials`: груз
   строителя должен покрыть всю постройку — `turns_to_build × ставка
   строителя` (конструктор: 2/ход) (`create.rs:126-147`); при нехватке —
   `TaskGetMaterials` со склада/грузовика (`ai-port-status.md:490-499`,
   `:531-535`).
5. **Экономика считается в начале хода команды** в порядке оракула: добыча и
   распределение → списание сырья мобильных строителей → оплата заводом из уже
   начисленного запаса → продвижение стройки
   (`ai-port-status.md:438-451`; порт: `max-brh/crates/max_core/src/game.rs:2926`,
   `:2989`). Склад комплекса пересчитывается из состава
   (`Access_UpdateResourcesTotal`), ручная запись поля `Complex` не переживает
   ход (`ai-port-status.md:570-573`).

### 1.2 Комплексы, склады и аллокация

- Здания одной базы должны входить в один комплекс; коннекторы
  (`TaskConnectionAssistant`) в порте ещё не реализованы (нужна разметка
  AccessMap, P7) — `max-brh/crates/max_core/src/ai/tasks/build.rs:1662-1679`.
- Склады: `ADUMP` (raw), `FDUMP` (fuel), `GOLDSM` (gold) — `domain-map.md:28-30`.
  ИИ добавляет склад, когда шахта заполняет существующий
  (`build.rs:1404-1477`, конец хода менеджера базы).
- Переполнение шахты без склада — потеря добычи: практика «шахта без
  склада рядом» плохая.
- Аллокация: на каждый тип — свой предел добычи по ресурсам клетки
  (`raw_mining_max`/`fuel_mining_max`/`gold_mining_max`); спрос ИИ
  (`UpdateMiningNeeds`) сводит дефицит по ставкам потребления и ёмкости
  `capacity_limit = 16` на шахту (`build.rs:863-1016`).

### 1.3 Разведка

- **Сюрвейер** (`SURVEYOR`, DSL `Surveyor`) размечает ресурсы клеток: при
  добавлении покрытия сканирует квадрат 3×3 вокруг себя и ставит бит видимости
  команды в `ResourceMapEntry` (`survey_area`,
  `max-brh/crates/max_core/src/ai/threat.rs:747-784`). Размечают также
  `MINELAYR`/`SEAMNLYR`/`COMMANDO`, но бит ресурсов ставит только сюрвейер.
- **Сканирование** — круг радиуса `ATTRIB_SCAN` в клетках
  (`Access_IsWithinScanRange`, `max-cpp-port/src/access.cpp:353-360`); зона
  обхода — квадрат ±scan (`max-brh/crates/max_core/src/ai/threat.rs:955-989`).
  Сканируют только юниты не в `ORDER_IDLE`, с флагом `SELECTABLE`
  (`scan_radius`, `threat.rs:439-473`). Сканеры: `SCANNER`, `AWAC`, `RADAR`,
  `FASTBOAT` (Escort), `SUBMARNE`, скауты.
- **Скрытность.** Тепловая карта — три слоя: полный, морской (поднимает только
  `CORVETTE`), наземный (только `COMMANDO`/`INFANTRY`)
  (`threat.rs:177-366`). Субмарина под водой без морского слоя не видна;
  коммандос без наземного слоя не виден (`threat.rs:541-612`).
- **Практика ИИ.** `TaskExplore` запрашивает SCOUT, AWAC, FASTBOAT, SUBMARNE
  (COMMANDO — только expert) и ведёт их в неисследованные клетки
  (`ai-port-status.md:255-277`); `TaskSurvey` обходит неизвестные ресурсы;
  разведчик атаки — `UpdateReconUnit` (`ai-port-status.md:136-144`).
  `CheckReconnaissanceNeeds`: тип-разведчик заказывается, когда замеченные
  вооружённые враги стреляют дальше, чем его скан
  (`max-brh/crates/max_core/src/ai/build_orders.rs:322-377`).
- **Радар.** `TaskRadarAssistant` ставит `RADAR`, если радара нет и миссия ещё
  длится достаточно (`build.rs:1616-1659`; полный `EvaluateNeedForRadar` в порте
  не реализован — отклонение порта, `ai-port-status.md:91`).

### 1.4 Расширение: где ставить базы и шахты

**Выбор континента и точки высадки** (`SelectStrategy` + `Continent`):

- континенты — 8-связные заливки суши (`land_continents`,
  `max-brh/crates/max_core/src/ai/strategy.rs:2957-3038`); жизнеспособен
  континент с плоской площадкой 4×4 (`strategy.rs:2705-2720`, `:2801-2829`);
- точка высадки не ближе `proximity_range + 4` (по умолчанию 14+4=18) от
  стартовых точек врагов **по обеим осям** (квадрат Чебышёва,
  `strategy.rs:2723-2751`, `:2794`);
- изоляция континента — ограниченный по стоимости обход (ортогональ 4,
  диагональ 6, потолок 24) до чужой суши (`strategy.rs:2831-2910`);
- стратегия диктует фильтр континента (§2.1), включая удалённость от центра
  карты (`strategy.rs:1102-1134`); сама точка — равновероятная плоская 4×4
  площадка выбранного континента (`strategy.rs:1136-1157`, `:2914-2945`).

**Площадка под здание** (`find_build_site_for_task`):

- кандидат: вся площадка (1×1 или 2×2) проходима и не занята юнитами/чужими
  планами стройки (`max-brh/crates/max_core/src/ai/tasks/create.rs:281-311`,
  `:340-411`);
- поиск — квадрат радиуса 8 вокруг желаемой точки; **для шахты** ценность
  площадки = сумма ресурсов в окне 4×4 (x−1..x+2, y−1..y+2), затем — близость
  (в порте — квадрат расстояния) (`create.rs:368-411`); в C++ — объёмный поиск
  по ресурсам разведки (отклонение порта, `create.rs:336-339`);
- шахта должна вставать на руду/топливо/золото: без ресурса в окне шахта
  ничего не даёт.

**Практика роста базы** (см. §1.6): заводы, жильё/экосферы/исследования,
ремонтные цеха, затем стратегическое расширение заводов; оборона —
`TaskDefenseAssistant` (турель; в порте разметка площадки не реализована —
`build.rs:1682-1699`), оборонительный резерв `TaskDefenseReserve`
(`ai-port-status.md:127-135`), минные поля по `minefield_density` (§2.1).

### 1.5 Бой

**Дистанции и видимость.**

- Дистанция стрельбы — круг радиуса `ATTRIB_RANGE` в клетках
  (`Access_IsWithinAttackRange`, `max-brh/crates/max_core/src/access.rs:638-684`):
  для субмарин/корветов дополнительно проверяется, что линия огня не пересекает
  сушу (`access.rs:648-683`).
- `ATTRIB_ATTACK_RADIUS` — радиус поражения вокруг точки попадания; ИИ при
  оценке угрозы складывает его с дальностью (`strategy.rs:2278-2279`).
- Цель должна быть видна команде (`visible_to_team`), иначе выстрела нет
  (`max-brh/crates/max_core/src/combat.rs:704-706`).

**Ответный огонь и sentry** (`UnitsManager_ShouldAttack`, порт
`combat.rs:683-754`; выстрел — `CheckReaction`, `combat.rs:758-779`):

- противовоздушные (`ANTIAIR`/`MOBILEAA`/`FASTBOAT`) отвечают только воздушным;
- `ORDER_IDLE`/`DISABLE`/взрыв — огня нет; скрытный атакующий
  (`COMMANDO`/`SUBMARNE`), не видимый жертве, не стреляет;
- компьютерная команда считает врагом всех; в Turn Based и в `ORDER_SENTRY`
  огонь открывается всегда; в реальном времени ответный огонь — только по
  юниту с выстрелами, чья дальность достаёт хотя бы один юнит команды
  (`combat.rs:719-753`);
- sentry — «дозор»: юнит стоит и реагирует огнём на вошедшую в радиус цель
  (`process_order_sentry`, `max-brh/crates/max_core/src/unit_order.rs:3826`).

**Наступление ИИ (порт A.4).**

- резерв `TaskAttackReserve` копит вооружённых юнитов и передаёт их атакам
  (`ai-port-status.md:127-135`); лимит задач атаки — от 3 до 8 по военной
  ценности команды (шаг 600, `strategy.rs:664-716`);
- `TaskAttack` — машина состояний WAIT → GATHER_FORCES → ADVANCE →
  NORMAL_SEARCH → ATTACK (`max-brh/crates/max_core/src/ai/tasks/mod.rs:62-79`,
  переходы — `max-brh/crates/max_core/src/ai/tasks/combat.rs:1490-1654`):
  готовность считается по суммарному проецируемому урону против
  `required_damage` целей; «зона атаки достигнута» в порте — лидер в пределах
  дальности стрельбы (отклонение порта, `ai-port-status.md:164-169`);
- `TaskKillUnit` на цель: потребный урон = прочность цели (или 1 для
  безоружной), запас — `hits × 5/4` плюс огонь защитников
  (`combat.rs:305-356`); юниты набираются по `GetExtendedWeightTable(target, 0x01)`
  (`combat.rs:358-371`);
- осторожность: `Ai_IsDangerousLocation` — клетка опасна, если карта урона в
  ней ≥ прочности юнита (`max-brh/crates/max_core/src/ai/mod.rs:672-691`);
  отход — `TaskRetreat` в безопасную клетку (`combat.rs:2907-3000`);
- саботаж: коммандос с клетки рядом с электронным юнитом (шанс по
  `max_percent`, украсть/отключить) (`max-brh/crates/max_core/src/ai/attack.rs:127-153`,
  `:606-741`).

**Ценность целей** — §2.3.

### 1.6 Производство: что строить в начале и середине

Порядок планирования ИИ (`PlanNextBuildJob` + `CheckNeeds`/ассистенты,
`max-brh/crates/max_core/src/ai/tasks/build.rs:358-1053`):

1. **Первый завод лёгкой техники** (`LIGHTPLT`) — всегда первым
   (`build.rs:365-382`).
2. **Второй — завод тяжёлой техники** (`LANDPLT`) (`build.rs:384-401`).
3. **Блок поддержки** (когда есть оба завода): `AIRPLT`, `HABITAT`,
   `GREENHSE`, `RESEARCH` — по одному (`build.rs:404-482`).
4. **Пропорции экосферы** (после постройки `AIRPLT`): спрос =
   `greenhouse_ratio × число_заводов / 10` (значения ratio — §2.1); спрос на
   `RESEARCH` = число `GREENHSE`; команда с наибольшими очками строит
   экосфер больше всех прочих (`build.rs:484-538`).
5. **Стратегическое расширение заводов** по стратегии (§2.1,
   `build.rs:543-716`), спрос = треть суммарного числа заводов.
6. **Ремонтные цеха** под каждый тип завода (`DEPOT`/`HANGAR`/`DOCK`/
   `BARRACKS`) и их ёмкость: один цех на `capacity × 2` клиентов
   (`build.rs:719-837`).
7. **Шахты по дефициту** (`UpdateMiningNeeds` → `TaskCreateBuilding(MININGST)`;
   приоритет ниже, если шахта уже есть — `build.rs:1023-1053`), склады в конце
   хода, `COMMTWR` при положительном балансе золота (`build.rs:1005-1013`).
8. **Ассистенты**: `CheckPower` — станции при дефиците энергии и малом
   воздушном складе (`total_storage < 50`; спрос по формуле §1.1), генераторы,
   когда спрос превышает генерацию (`build.rs:1234-1333`); `CheckWorkers` —
   `HABITAT` по потолку
   потребления/3 (`build.rs:1186-1231`); `TaskRadarAssistant` — радар (§1.3).

**Производство юнитов** (`plan_unit_production`, `build.rs:1069-1149`):
свободный завод при запасе комплекса raw>10 и fuel>10 бросает
`GetFilteredWeightTable(INVALID_ID, 0x03)` → `RollUnitType` → `TaskObtainUnits`
одного типа. Состав таблицы и множители стратегии — §2.2. Без замеченного
врага у тяжёлого завода может не быть кандидатов — производство не стартует
(`ai-port-status.md:559-564`).

**Стартовая загрузка миссии** (`RollTeamMissionSupplies`) в порте не
реализована (`ai-port-status.md:25`); стартовый депозит сгорает при высадке и в
экономике не участвует (`ai-port-status.md:848-908`).

### 1.7 Исследования и апгрейды

- **Выбор темы** (`DetermineResearchProjects`): быстрейшая тема команды по
  `turns_to_complete` с поправками: RANGE /2, SHOTS ×(5 − уровень%5), SPEED ×2;
  старт — ATTACK без поправок, COST не рассматривается
  (`max-brh/crates/max_core/src/ai/research.rs:58-132`). Каждый включённый
  `RESEARCH` переводится на выбранную тему.
- **Выбор апгрейда** (`ChooseUpgrade`): самый дешёвый из стратегических
  заказов; generic-заказ выигрывает, только если вдвое дешевле, после первой
  замены — строго дешевле (`research.rs:140-200`).
- **Покупка**: цикл в начале хода, пока цена ≤ казны команды
  (`purchase_upgrades`, `research.rs:255+`; порядок вызовов —
  `strategy.rs:1399-1410`). Апгрейды покупаются на заработанное золото
  (`ai-port-status.md:848-870`).
- **Шаг апгрейда** — по базовому значению атрибута (1/2/5/10)
  (`UpgradeUnitType`, `research.rs:216+`).
- **Заказы на апгрейды по стратегиям** — §2.1 (стратегические списки) и
  общий список (`build_orders.rs:690-784`); стратегический список строит типы
  под стратегию, generic — универсальный приоритетный набор
  (MissileLauncher/RANGE, Radar/SCAN, GunTurret/ATTACK…, Scanner/SCAN, Scout/SPEED…).

---

## 2. Стратегии оригинала (`AiStrategy`)

Перечисление из 10 стратегий и поведение порта A.1–A.6. Базовый источник —
`max-brh/crates/max_core/src/ai/strategy.rs` (выбор, континенты, кланы) и
`max-brh/crates/max_core/src/ai/build_orders.rs` (заказы), оракул —
`max-cpp-port/src/aiplayer.cpp`.

### 2.1 Что делает каждая стратегия

**Общая схема по шагам** (одинакова для всех):

1. `SelectStrategy`: веса стратегий по географии карты и сложности
   (`strategy.rs:866-1045`) — см. таблицу весов ниже;
2. фильтр континентов под стратегию и удалённость от центра
   (`strategy.rs:1048-1134`);
3. бросок континента по размеру и точки высадки 4×4 (`strategy.rs:1136-1157`);
4. клан по стратегии (`select_team_clan`, `strategy.rs:1183-1241`): Defensive →
   SevenKnights (6/7) / AxisInc; Missiles → AyersHand; Air → TheChosen;
   Sea → CrimsonPath; ScoutHorde → SacredEight; TankHorde → Musashi;
   FastAttack → SacredEight; CombinedArms → VonGriffin/AyersHand/Musashi;
   Espionage → CrimsonPath / VonGriffin;
5. `greenhouse_ratio` и `minefield_density` (`strategy.rs:1244-1294`);
6. `UpdateWeightTables` — множители типов во всех 18 таблицах
   (`max-brh/crates/max_core/src/ai/weight_tables.rs:673-724`);
7. `init_tasks` — ассистенты, резервы, разведка/разминирование
   (`strategy.rs:1441-1675`);
8. каждый ход: `BeginTurn` → стратегические/generic заказы → покупка апгрейдов
   → исследование → напоминания (`strategy.rs:1301-1438`); стройка и юниты —
   менеджером базы (§1.6).

**Веса выбора** (`strategy.rs:942-974`; `count` — число жизнеспособных
континентов, `close` — в близкой близости друг к другу, `isolated` —
изолированных):

| Стратегия | Вес | Условия |
|---|---|---|
| Missiles | count | всегда |
| Defensive | count | Apprentice+; на Average+ (если TankHorde не форсирована) — ещё +count |
| ScoutHorde | 1 (если есть изолированные) иначе count | Average+ и вес TankHorde = 0; ×2 на Master, ещё ×2 на God |
| Air | 2 × close | всегда |
| Sea | 2 × isolated | всегда |
| FastAttack | count − close | всегда |
| CombinedArms | 2 × (count − close) | всегда |
| Espionage | count | Expert+ |
| TankHorde | 1/6/12/24 | крупнейший континент ≥ 80 клеток и жизнеспособен ровно один (Average/Expert/Master/God) |

Выбор: принудительная `menu_team_strategy_setting` действует только при
ненулевом весе; иначе один взвешенный бросок RNG с исключением стратегий,
уже занятых другими компьютерными командами (`strategy.rs:978-1044`). При
`Random` стратегия берётся по клану: TheChosen→Air, CrimsonPath→Sea,
AyersHand→Missiles, SacredEight→FastAttack, SevenKnights→Defensive, прочие→
CombinedArms (`strategy.rs:1452-1461`).

**Поведение по стратегиям** (заводы/заказы/мины):

- **Defensive** — садится далеко от центра карты (`strategy.rs:1102-1118`);
  клан SevenKnights; ratio 7–12, мин больше всех (0–144, `strategy.rs:1271-1275`);
  веса: GunTurret ×3, MissileLauncher ×3, AntiAir ×3 (`weight_tables.rs:675-679`);
  заказы: MissileLauncher/RANGE+ATTACK, Radar/SCAN, GunTurret/все атрибуты,
  AntiAir/ROUNDS+RANGE+ATTACK (`build_orders.rs:505-522`); расширение —
  только LIGHTPLT (`build.rs:543-555`).
- **Missiles** — клан AyersHand; ratio 4–7; мины 25 % случаев (0–48);
  веса MissileCrawler ×5, MissileCruiser ×5; заказы: MissileCrawler/RANGE+
  ATTACK+SPEED, Scanner/SCAN+SPEED, MissileCruiser/RANGE+ATTACK+SPEED,
  Escort/SCAN+SPEED (`build_orders.rs:524-543`); расширения заводов не строит
  (`build.rs:557`).
- **Air** — континенты в близкой близости, посадка далеко от центра;
  клан TheChosen (Air); ratio 7–12; мины в 50 % случаев (0–48);
  веса Fighter ×5, Bomber ×5; заказы: Fighter/ATTACK+RANGE+ROUNDS+HITS+ARMOR,
  AWAC/SCAN, Bomber/ATTACK+ROUNDS+HITS+ARMOR (`build_orders.rs:545-562`);
  расширение AIRPLT (`build.rs:559-588`).
- **Sea** — только изолированные континенты, посадка далеко от центра;
  клан CrimsonPath; ratio 7–12; мины в 50 % случаев (0–48); веса ×2:
  Escort, Corvette, Submarine, Gunboat, MissileCruiser; заказы:
  Gunboat/ATTACK+ARMOR+HITS+ROUNDS, MissileCruiser/RANGE+ATTACK, Submarine/
  ATTACK+SCAN, Escort/все, Corvette/ATTACK+ROUNDS+SPEED+SCAN
  (`build_orders.rs:564-590`); расширение SHIPYARD (`build.rs:590-619`).
- **ScoutHorde** — посадка у центра карты (`strategy.rs:1121-1134`); клан
  SacredEight; ratio 5, мин нет; веса: +Scout в таблицы и Scout ×10;
  заказы: Scout/ATTACK+ARMOR+HITS+SPEED (`build_orders.rs:592-597`);
  расширение LIGHTPLT (`build.rs:621-632`).
- **TankHorde** — форсируется одной большой сушей; клан Musashi; ratio 5,
  мин нет; веса Tank ×10; заказы: Scout/SPEED, Tank/ATTACK+ROUNDS+HITS+
  ARMOR+SPEED+RANGE (`build_orders.rs:599-611`); расширение LANDPLT
  (`build.rs:634-645`).
- **FastAttack** — континенты не в близкой близости; клан SacredEight;
  ratio 4–7; мины 25 % (0–48); веса: AssaultGun ×3, Bomber ×2, MobileAntiAir
  ×2, Corvette ×2, Escort ×2; заказы: Scout/SCAN, AssaultGun/ATTACK+ROUNDS+
  RANGE+SPEED, MobileAntiAir/*, Bomber/ATTACK, Escort/*, Corvette/*
  (`build_orders.rs:613-645`); расширение LIGHTPLT и LANDPLT (спрос пополам,
  `build.rs:647-669`).
- **CombinedArms** — континенты не в близкой близости; клан случайный из
  VonGriffin/AyersHand/Musashi; ratio 4–7; мины 25 %; веса Tank ×5,
  MissileCrawler ×5; заказы: MissileCrawler/RANGE, Tank/ATTACK+ARMOR+HITS,
  Scanner/SCAN+SPEED, MissileCrawler/ATTACK+SPEED, Tank/ROUNDS+SPEED
  (`build_orders.rs:647-664`); расширение LANDPLT (`build.rs:671-682`).
- **Espionage** — посадка далеко от центра; клан CrimsonPath / VonGriffin;
  ratio 4–7; мины 25 %; веса: Submarine ×4, Infiltrator ×4, MissileCrawler ×2,
  MissileCruiser ×2; заказы: Infiltrator/SCAN+SPEED, MissileCrawler/RANGE,
  Submarine/ATTACK+SCAN, Scanner/SCAN, AWAC/SCAN, MissileCruiser/RANGE,
  APC/SPEED (`build_orders.rs:666-684`); расширение TRAINHAL
  (`build.rs:684-713`).
- **Random** — до первого хода без стратегии (таблицы без множителей,
  `weight_tables.rs:722`); в `init_tasks` стратегия определяется кланом
  (`strategy.rs:1452-1461`).

### 2.2 Вес-таблицы (фазы A.1–A.6 порта)

18 таблиц `AiPlayer` (`aiplayer.hpp:93-110`; порт — `strategy.rs:200-234`,
заполнение — `weight_tables.rs:54-666`). Таблицы сопоставлены классам задач и
типам целей: ground_defense, scout, tanks, assault_guns, missile_launcher,
air_defense, aircrafts, bomber, «9», fastboat, corvette, submarine,
battleships, missileboat, support_ships, commando, infantry, generic.

Ключевые механизмы:

- **`RollUnitType`** — один бросок RNG `generate(total_weight)`, перебор в
  порядке вставки (`max-brh/crates/max_core/src/ai/weight.rs:141-162`);
- **`RebuildWeightTables(type, factor)`** — умножение веса типа во всех 18
  таблицах (`weight_tables.rs:728-748`); множители стратегий — таблица §2.1;
- **`GetWeightTable(INVALID_ID)`** (производство) — композиция: air defense +
  bomber + submarine + (expert) commando + таблицы всех замеченных типов;
  неизвестные типы — generic (`build_orders.rs:75-142`);
- **`GetFilteredWeightTable(flags)`** — 0x01 убирает `STATIONARY`, 0x02 —
  `REGENERATING_UNIT` (`build_orders.rs:143-173`); производство заводов
  использует флаги 0x03 (`build.rs:1110-1112`);
- **`GetExtendedWeightTable(target, flags)`** — под цель: alien+expert →
  только COMMANDO; прочий alien → таблица ADUMP; стационарная цель у воды →
  +CORVETTE (Average+: +SUBMARNE); типы, чьё оружие не достаёт поверхности
  цели, обнуляются (`build_orders.rs:198-275`);
- порог сложности (`opponent`): Apprentice/Average/Expert — включают записи в
  таблицах (`weight_tables.rs:56-58`).

### 2.3 ThreatMap и ценность целей

**Карта угроз** (`AiPlayer::GetThreatMap`, порт `strategy.rs:2081-2226`):

1. **Уровень риска по типу юнита** (`ThreatMap::GetRiskLevel`,
   `max-brh/crates/max_core/src/ai/threat.rs:1168-1182`): APC — 7, Submarine —
   6, Infiltrator — 5, Surveyor — 2, воздушные — 3, прочие — 1.
2. **Уровни осторожности**: AvoidNextTurnsFire (огонь этого и следующих
   ходов: кольца досягаемости с движением), AvoidAllDamage (огонь + марш),
   AvoidReactionFire (только огонь с места), None (`strategy.rs:2288-2404`).
3. **Стационарная оборона** (`DetermineDefenses`, `strategy.rs:2229-2262`):
   каждое вооружённое здание с выстрелами красит урон −attack×shots в круге
   `range − 3` (если нет MOVE_AND_FIRE).
4. **Замеченные враги** (`DetermineThreats`, `strategy.rs:2265-2405`):
   кольца радиуса `range + attack_radius`, для AvoidNextTurnsFire — ещё
   кольца движения ((speed+1)×n/(n+1) на оставшиеся выстрелы); урон =
   attack × shots, ограничен боезапасом.
5. **Слои**: damage_potential_map (урон) и shots_map (выстрелы), обе i16
   (`threat.rs:1108-1124`); отрицательные значения (своя оборона) обнуляются —
   `NormalizeThreatMap` (`strategy.rs:2492-2499`); воздушная карта суммируется
   с наземной (`strategy.rs:2142-2147`, `:2485-2489`).
6. **Маска видимости** по тепловым картам противников: слой зависит от уровня
   риска (морской — stealth_sea, наземный скрытный — stealth_land, водный —
   особый случай, иначе — complete) (`strategy.rs:2149-2186`).
7. **Мины**: плотность своей `mine_map` добавляется в урон, +1 выстрел на
   клетку; замеченные мины врага — точечно attack/+1 (`strategy.rs:2188-2223`).
8. **Броня**: `ThreatMap::Update(armor)` пересчитывает урон как
   damage + shots × (карта_броня − броня_юнита) (`threat.rs:1211-1223`); оценка
   клетки для юнита — `get_damage_potential` (`strategy.rs:2031-2055`).

**Ценность целей** (`ai/attack.rs`):

- **`GetTargetValue`** (`attack.rs:49-74`): дорогой юнит (turns > 4) — его
  дальность (≥10, коммандос/субмарина, turns<8), иначе 10; дешёвый — его скан.
- **`GetTargetWorth`** (`attack.rs:326-346`): (rounds × damage × turns × 7) /
  (hits × 12), кламп 1..7.
- **`GetTargetFlags`** (`attack.rs:360-423`) — приоритет (меньше — лучше):
  вооружённая цель + (attack/8)×8 (attack>35 → +0x38); видимая +0x80; alien
  +0x08; саботажная цель +шанс/13 и +0x40 мобильной; выстрел убивает цель
  +0x40 и +0x38 ключевым зданиям; результат = 0xFF − сумма.
- **`IsPriorityTarget`** (`attack.rs:349-353`): `GREENHSE`/`MININGST` противника
  — приоритет, если очки врага выше своих.
- **Выбор цели** (`SelectTargetToAttack`, `attack.rs:434-577`): минимум score
  (флаги + cooldown <<7), при равенстве — **меньший** ответный урон
  (damage_potential, если он ≥ прочности атакующего), затем — меньшие hits;
  мины — только при attack_radius или turns<6.
- **Ключевые объекты** (`IsKeyFacility`, `strategy.rs:575-590`): MININGST,
  GREENHSE, COMMTWR, RESEARCH, LIGHTPLT, LANDPLT, SHIPYARD, AIRPLT, TRAINHAL,
  POWGEN, POWERSTN. Замеченный ключевой объект/строящий конструктор →
  `TaskAttack` (`strategy.rs:481-531`, `:1649-1661`).

---

## 3. Чебышёв: инвентарь метрики и формулы для дерева

### 3.1 Где метрика уже Чебышёвская (или на её грани)

| Место | Что делает | Источник |
|---|---|---|
| Затухание звука `GetDistanceAttenuation` | `min(max(|dx|,|dy|), 112)`, линейно 1 − d/112 — чистая Чебышёв-метрика | `max-cpp-port/src/sound_manager.cpp:853-857`; порт `max-brh/crates/max_app/src/sfx.rs:343-346` |
| Опасная близость высадки `Continent::IsDangerousProximity` | «враг ближе `r`» = обе оси |dx| ≤ r и |dy| ≤ r — Чебышёв-квадрат (r = proximity_range+4, по умолчанию 18) | `strategy.rs:2723-2751`, `:2794` |
| Близкая близость континентов `IsCloseProximity` | ширина ≤ 2r и высота ≤ 2r — Чебышёв-габарит | `strategy.rs:2690-2694` |
| Зона обхода сканирования | квадрат ±scan (Чебышёв-диск), внутри фильтр-круг | `threat.rs:955-989`; круг — `max-cpp-port/src/access.cpp:353-360` |
| Разметка ресурсов сюрвейером | квадрат 3×3 — Чебышёв-кольцо радиуса 1 | `threat.rs:747-784` |
| Плотность минного поля при засветке мины | кольцо радиуса 1 вокруг мины | `strategy.rs:592-608` |
| Поиск цели разведки `find_search_destination` | обход клеток **в порядке Чебышёв-радиуса** (кольца max(|dx|,|dy|)) | `max-brh/crates/max_core/src/ai/tasks/search.rs:266-288`; C++-спираль — `max-cpp-port/src/tasksearchdestination.cpp:139`, `:204`; отклонение порта — `ai-port-status.md:311-314` |
| Шаг движения `Paths_CalculateStep` | ортогональ — 1, диагональ — 1.5 (король с диагональным штрафом); клетка = 4 четверть-очка | `max-cpp-port/src/paths.cpp:292-329`; `ai-port-status.md:641-645` |
| Демо-дерево драйвера (эталон) | `chebyshev()`, `ThreatMap::threat_at/count_at` по радиусу; условия/действия `ThreatNearOwnUnit { radius }`, `RetreatFromThreat { radius, steps }`, `AttackNearestEnemy { max_range }` | `max-brh/crates/max_drivers/src/bt/blackboard.rs:99-102`, `:81-96`; `max-brh/crates/max_drivers/src/bt/tree.rs:98-131`; дерево — `max-brh/crates/max_drivers/src/bt/driver.rs:55-90` |

**Предупреждение Разработчику — где метрика НЕ Чебышёвская** (не подменять
в дереве):

- `Access_GetApproximateDistance` = 2·max + min — аппроксимация евклидовой в
  полуклетках (`max-cpp-port/src/access.cpp:386-399`, порт
  `max-brh/crates/max_core/src/access.rs:615-623`);
- радиусы сканирования и атаки — евклидовы круги dx²+dy² ≤ r²
  (`access.cpp:353-360`, `:409+`);
- `ZoneWalker`/`CircumferenceWalker` — обход евклидова круга
  (`max-cpp-port/src/circumferencewalker.cpp:26-150`, порт
  `threat.rs:52-171`); им красятся карты угроз и ищутся площадки атаки;
- `squared_distance` — везде в сравнениях близости
  (`access.rs:569-573`, `strategy.rs:1704-1736`, `:1896-1917`).

Дерево решений строит **собственные** оценки (вход — только `PlayerView`,
никогда не `AiState` встроенного ИИ; `observer.rs:24-30`,
`ai-plugin-design.md:398-400`). Прецедент собственной карты угроз драйвера —
BT-драйвер: веса «видимый = 1, замеченный = 2» объявлены данными драйвера, не
каноном (`blackboard.rs:33-51`).

### 3.2 Базовые определения

Для клеток A = (xA, yA), B = (xB, yB):

- **Чебышёв-расстояние**: d∞(A,B) = max(|xA−xB|, |yA−yB|).
- **Кольцо** R(p, k) = { c : d∞(p, c) = k }; **диск** D(p, k) = { c : d∞(p, c) ≤ k }.
- **Стоимость марша по оракулу** (ортогональ 1, диагональ 1.5, в четверть-очках
  клетка = 4): C(A,B) = d∞ + ½·min(|dx|,|dy|) = ½·(|dx| + |dy| + d∞) — «Чебышёв
  с диагональной наценкой». d∞ — нижняя оценка ходов короля, C — оценка с
  наценкой оракула.

### 3.3 Кольца угроз (бой и отход)

Вход: список видимых врагов E = { e }, для каждого — клетка и вес w(e).

**Вес врага** (данные дерева): базово w(e) = 1 (видимый) / 2 (замеченный) — как
в эталонном драйвере (`blackboard.rs:48-51`); усиление — до w(e) =
attack(e) × shots(e) (так красит угрозу встроенный ИИ, `strategy.rs:2422`).

**Кольцевая оценка клетки**:

T(c) = Σ_e w(e) · g(d∞(e, c)), где g(k) = (R(e) − k) / R(e) при k ≤ R(e), иначе 0;
R(e) = range(e) + attack_radius(e) — радиус угрозы встроенного ИИ
(`strategy.rs:2278-2279`); диапазон угрозы с движением — R(e) + speed(e)/2
(аналог AvoidNextTurnsFire, `strategy.rs:2289-2315`).

**Правила дерева** (пороги — данные, каноническая основа в скобках):

- клетка опасна для юнита u, если T(c) ≥ hits(u) (оракул: damage_potential ≥
  hits — `ai/mod.rs:672-691`, `strategy.rs:2031-2055`);
- отход: из D(u, k_угрозы) в клетку с минимальным T и максимальным
  d∞(u, ближайший враг), шаг — по кольцу (эталон: `RetreatFromThreat`,
  радиус 3, 3 клетки — `driver.rs:85-88`);
- занятие позиции: среди клеток с d∞(u, цель) ≤ range(u) выбрать клетку с
  минимальным T (аналог `choose_site_for_attacker`, `attack.rs:827-898`);
- условие «угроза близко» для ветки дерева: ∃ e: d∞(u, e) ≤ k_угрозы.

### 3.4 Кольца расширения (базы, шахты, заводы)

**Оценка клетки под шахту** (вход — ресурсы, видимые слоту):

E_mine(c) = α·Ore(c) − β·d∞(c, hub) − γ·T(c) − δ·(1 − Flat(c)),
где Ore(c) = Σ ресурсов в окне 4×4 (x−1..x+2, y−1..y+2) — окно встроенного ИИ
(`create.rs:379-389`); hub — центр масс команды (аналог
`team_cluster_coordinates`, `strategy.rs:2607-2636`); Flat(c) = 1, если окно —
суша без чужих юнитов (аналог `is_flat_site` 4×4 и `is_valid_building_site`);
α, β, γ, δ — веса дерева. Кандидаты перебираются кольцами d∞ вокруг hub или
вокруг известной руды, радиус ≤ 8 (окно поиска встроенного ИИ —
`create.rs:368-372`).

**Оценка клетки под завод/жильё/исследования**:

E_build(c) = α'·Связность(c) − β'·d∞(c, hub) − γ'·T(c), Связность — доля соседних
клеток кольца 1, занятых своей базой (прообраз коннекторов `ConnectionAssistant`,
`build.rs:1662-1679`).

**Выбор континента под базу** (вход — карта суши из `ViewMap.surface`):

- счёт континента: S(конт) = size − κ·d∞(центр(конт), центр_карты), знак κ по
  стратегии: оборонительные (Defensive/Air/Sea/Espionage) — κ > 0 (дальше от
  центра лучше), ScoutHorde — κ < 0 (ближе к центру), прочие — κ = 0
  (основа — фильтры встроенного ИИ, `strategy.rs:1102-1134`);
- безопасность площадки: d∞(c, старт_врага) > proximity_range + 4 по каждой
  оси (квадрат, `strategy.rs:2723-2751`) — в дереве: проверка по d∞ с запасом;
- точка высадки — случайная плоская 4×4 площадка выбранного континента
  (канон `strategy.rs:2914-2945`).

### 3.5 Близость целей (выбор цели и приказ)

**Оценка цели t для юнита u** (комбинирует ценность встроенного ИИ и
Чебышёв-близость):

P(t) = w₁·(0xFF − flags(t)) + w₂·Worth(t) − w₃·d∞(u, t) / Reach(u) − w₄·(hits(t) − Damage(t))/hits(t),

где flags(t)/Worth(t) — порт A.4 (§2.3, `attack.rs:326-423`; допустимо
использовать те же данные, так как они — чистые функции типа/состояния цели);
Reach(u) = range(u) + attack_radius(u); Damage(t) — суммарный проецируемый
урон группы по цели (аналог `TaskKillUnit::UpdateDemand` с запасом 5/4,
`combat.rs:305-356`); w₁…w₄ — веса дерева. Правило встроенного ИИ при равенстве
score: брать цель с **меньшим** ответным уроном (потенциал ≥ прочности
атакующего), затем с меньшими hits (`attack.rs:544-567`) — в дереве это
слагаемые w₂/w₄.

**Оценка марша**: M(t) = C(u, t) / speed_клеток_за_ход(u); при M > 1 цель —
«вне хода»: ветка сближения (шаг на кольцо d∞(u, t) − speed) или ветка
ожидания резерва (аналог машины состояний `combat.rs:1490-1654`).

**Приоритет приказа** при нескольких целях: упорядочить цели по P(t),
назначить каждой группе юнитов по убыванию; лимит параллельных атак — как у
встроенного ИИ, от 3 до 8 по военной ценности (шаг 600,
`strategy.rs:664-716`).

### 3.6 Вычислительные приёмы (для Разработчика)

- кольцевые суммы считать через гистограмму колец: S(k) = Σ_{d∞=k} v(c) и
  префикс Σ_{k≤K} — один проход по окрестности вместо повторных;
- все радиусы колец — целые клетки; кольца обрезаются границей карты
  (образец — `search.rs:266-288`);
- дерево работает от `PlayerView`: в `FogOfWar` кольца строятся только по
  видимым юнитам/ресурсам, в `Full` (dev) — по всем (§4.1); отдельной карты
  угроз встроенного ИИ в дереве нет и быть не может (§4.2 `ai-plugin-design.md`).

---

## 4. Обучающий харнесс: Full-наблюдение, сценарий против builtin, метрики

### 4.1 Режимы «видит всё»: что чем пользоваться

| Механизм | Что делает | Влияние на симуляцию | Когда использовать |
|---|---|---|---|
| `Visibility::Full` (наблюдение драйвера) | все юниты и все ресурсы в `PlayerView` | **нет**: `observe` — чистая проекция, не меняет `seq`/снапшот/CRC | обучение и отладка скриптового ИИ |
| `AiState.all_visible` (`GameManager_AllVisible`) | все юниты видимы всем командам внутри симуляции | **да**: флаг входит в дайджест (`ai/mod.rs:143-145`) | только тесты самой видимости |
| `--no-fow` / `no_fow=1` | рисуются все юниты (представление) | нет | ручной осмотр партий (`ai-port-status.md:544-552`) |

**Порядок включения Full** (обучение): сборка с флагом
`dev-unfair-observer` (`max-brh/crates/max_core/Cargo.toml:32-37`,
`observer.rs:74-93`); манифест драйвера — `Fairness::Unfair`
(`max-brh/crates/max_drivers/src/manifest.rs:25-31`, `:77-78`); в релизной
сборке Full отсутствует и нечестный драйвер не устанавливается (гейт G5:
`max-brh/crates/max_core/tests/observer.rs:146-178`,
`max-brh/crates/max_drivers/tests/driver_host.rs:344-365`); в UI помечается
«ИИ видит всё» (`ai-plugin-design.md:393-396`).

### 4.2 Сценарий против builtin

**Прецедент** — LLM-смоук: `App::start_local_game_with_llm_transport`
(`max-brh/crates/max_app/src/local.rs:915-921`), партия deepseek-flash против
встроенного ИИ, 20 ходов, `world=5`, `seed=7`, `opponent=1`,
`start_gold=150`, Turn Based, VictoryType::Duration — разбор
`build/llm-smoke/gold-report.md:1-7`, `:23-41`. Для скриптового дерева та же
обвязка: слот дерева — `SlotDriver::External` (`driver_slot.rs`-семантика,
`max-brh/crates/max_core/tests/driver_slot.rs:1-30`), противник — `Builtin`
(встроенный ИИ), ход закрывается через хост; таймаут/ошибка — лестница
фолбэка `Pass → BuiltinForTurn → BuiltinForMatch` (по умолчанию
`BuiltinForTurn`, `ai-plugin-design.md:442-459`).

**Детерминизм итераций**: сид партии задаёт хост (`match_seed`), драйвер RNG не
трогает (N2); карта слотов вне снапшота/CRC (гейт G1,
`driver_slot.rs:73-88`). Один seed → воспроизводимый replay; набор для
обучения — фиксированная сетка «миры × сиды» (как `world=5` в смоуке), метрики
усредняются по сидам.

**Каркас сценариев ядра** — харнесс фазы 5
(`max-brh/crates/max_core/tests/support/phase5.rs`): база ИИ (RED, Computer) +
пассивный противник (GREEN, Player), `red_base`/`green_base` (`:170-216`),
раунды через машину хода `play_rounds_observed` (`:373-437`), сэмплирование
задач внутри хода `AiObservation` (`:447-527`), CRC-пины (`:663-671`). Для
дерева против builtin GREEN делается Computer-слотом с `Builtin`.

**Вход дерева**: `PlayerView` (снимок) + журнал `AiVisibleEvent` + агрегат
истории после ресинка (`ai-plugin-design.md:461-499`; эталонный драйвер —
`max-brh/crates/max_drivers/src/bt/*`, бюджет операций тика — `tree.rs:41-84`,
`driver.rs:52`). Приказы — через фильтр владения и лимит
`max_orders_per_turn` (`ai-plugin-design.md:420-440`).

### 4.3 Метрики качества для итераций (предложение, 5 штук)

Все значения читаются из `PlayerView`/истории событий (источники полей —
`max-brh/crates/max_core/src/observer.rs:123-426`); в `Full`-режиме — без
тумана. Считаются на границах ходов; итог — среднее по сетке сидов.

| № | Метрика | Определение | Источник данных |
|---|---|---|---|
| M1 | **Экономический темп** | Δ(credits + потрачено_на_апгрейды) за партию, нормированное на ход; плюс дельта чистых запасов raw/fuel комплексов | `ViewEconomy.gold`, `stats_gold_spent_on_upgrades` (`observer.rs:373-397`), `Complex.raw/fuel` |
| M2 | **Захват ресурсов** | суммарная аллокация шахт Σ total_mining (и доля разведанных ресурсных клеток, покрытых шахтами в радиусе добычи) | `ViewUnit.total_mining` (`observer.rs:247-253`), `ViewMap.resources` (`observer.rs:155-169`) |
| M3 | **Военная ценность и обмен** | Σ стоимости (turns × ставка сырья, `strategy.rs:2563-2572`) своих вооружённых юнитов; коэффициент обмена = Σ стоимость потерь врага / (1 + Σ стоимость своих потерь) | `ViewEconomy.team_unit_counters`, `casualties` (`observer.rs:388-391`) × стоимость типа |
| M4 | **Разведка/засветка** | доля клеток карты в покрытии сканирования своих юнитов (радиусы `ATTRIB_SCAN` из статических данных типов) либо число замеченных врагов за партию (события `EnemySpotted`) | `ViewUnit.grid` + типовые данные `ATTRIB_SCAN`; журнал/история событий (§4.6.2) |
| M5 | **Исход партии** | траектория `team_points`/`score_graph` и ход победы/поражения (или достигнутая доля лимита к концу лимита ходов) | `ViewEconomy.team_points`, `score_graph` (`observer.rs:382-393`), `ViewPhase.victory_type/limit` (`observer.rs:124-140`) |

**Протокол итераций**: (а) фиксированная сетка миров и сидов; (б) каждая
итерация дерева прогоняет сетку против builtin (противника фиксированной
сложности `opponent`), собирает таблицу M1–M5; (в) регрессия — пороги по
каждой метрике (аналог golden-порогов); (г) детерминизм — два прогона одного
сида дают одинаковый replay (проверка, что дерево не зависит от порядка
событий). Тесты размещаются по `test-organization.md`: интеграционные сценарии
дерева против builtin — `tests/*.rs`, QA-отчёты/трассы партий — `max-brh-qa/`.

**Предостережение о CRC**: любые правки встроенного ИИ сдвигают пины фазы 5
(`ai-port-status.md:375-387`); харнесс дерева (драйвер) их не трогает — карта
слотов вне снапшота (`driver_slot.rs:73-88`).

---

## 5. Открытые вопросы (до начала реализации уточнить у владельца)

1. **Цель обучения**: дерево должно воспроизводить решения встроенного ИИ
   (супервизорный эталон) или достаточно превосходить его по M1–M5? От этого
   зависит, какие действия встроенного ИИ фиксируются как «правильные».
2. **Режим наблюдения финальной версии**: тренировка на `Full` очевидна; но
   целевой режим продукта — `FogOfWar`. Требуется ли «дистилляция» дерева на
   честное наблюдение после обучения.
3. **Пороговые значения метрик** (что считать «натасканным» деревом) и сетка
   «миры × сиды × сложности противника» — данные, которые задаёт владелец.
4. **Степень использования данных встроенного ИИ**: формулы §3.5 ссылаются на
   ценность целей порта A.4; если дерево должно быть независимо от
   `max_core::ai`, эти функции надо пересчитать из `PlayerView` (это отдельная
   работа для Разработчика).
