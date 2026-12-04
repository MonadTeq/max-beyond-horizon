# Статус порта ИИ и план фазы A

Результат аудита 1.2.1 (сверка `max_core::ai` с C++-оракулом). Этот документ —
рабочая база для фазы **A** (полный порт ИИ 1:1) и перечень уже закрытых
багфиксов (фаза **B**).

## Итог аудита

Каркас ИИ портирован аккуратно, но **поведенческая часть — в основном
упрощения**, а не 1:1 с C++. Текущий ИИ — упрощённая эвристика.

## Что совпадает 1:1

- перечисление 10 стратегий (`AiStrategy`), маппинг клан→стратегия,
  `RollGreenhouseRatio`/`RollMinefieldDensity`;
- константы приоритетов задач, реестр типов задач (49 имён / 44 класса);
- RNG-алгоритм, диспетчеризация жизненного цикла задач.

## Критичные расхождения (влияют на поведение)

| # | Область | Статус | Что расходится |
|---|---|---|---|
| 1 | Вес юнитов / состав армии | частично (A.3) | таблицы заполняются и используются (`GetWeightTable`/`GetFilteredWeightTable`/`GetExtendedWeightTable`, `RollUnitType`); `ChooseUpgrade` портирован в A.5 |
| 2 | Выбор стратегии/высадки | закрыто (A.2) | — |
| 3 | Производство | закрыто (A.3), кроме резерва | эвристика заменена на `PlanNextBuildJob`/`UpdateMiningNeeds`/`CheckPower`/`CheckWorkers`/склады `EndTurn`; производство юнитов по весам; нет `RollTeamMissionSupplies` (стартовая загрузка) и `TaskAttackReserve` (A.4) |
| 4 | Бой | частично (A.4) | наступление, резерв, ценз целей, `EvaluateAttackReadiness` и `AiAttack_GetTargetFlags` портированы; нет `TransporterMap`/марша, слияния атак и `TaskSupportAttack`; см. ниже |
| 5 | Разведка | закрыто (A.6) | `TaskExplore` целенаправленно исследует карту (`TaskSearchDestination`), запрашивает разведчиков по типам |
| 6 | Флот | закрыто (A.6) | `AttemptTransport`/`TaskTransport`: переправа наземных юнитов морским транспортом; морская разведка (`FASTBOAT`/`SUBMARNE`) и `SEATRANS` запрашиваются |
| 7 | Исследования/апгрейды | закрыто (A.5) | `DetermineResearchProjects`, `ChooseUpgrade`, `UpgradeUnitType`, `ChooseInitialUpgrades` портированы |
| 8 | Детерминизм | не бит-в-бит | другой порядок решений → при том же seed другие ходы |

## Фаза B — закрытые багфиксы (коммит `b9eb781`)

1. `EndTurn` у Attack/KillUnit вызывал `BeginTurn` → исправлено (`kill_unit_end_turn`/`attack_end_turn`).
2. `create_building_activate` терял `building_id` → исправлено (используется, порт `Activate`/`Finish`/`AddUnit`).
3. `attack_priority` жёстко `ATTACK_DEFAULT` → заменено на `priority_of`; формула `TaskAttack::GetPriority` внедрена.
4. `TaskMineAssistant` получал `CHECK_ASSAULTS` → `FRONTIER` (`taskmineassistant.cpp:27`).
5. Морские мины убирал наземный `MineLayer` → `SeaMineLayer` по `Access_GetModifiedSurfaceType` (`taskremovemines.cpp:101-112`).
6. `TaskAttack::GetPriority`/`TaskGetMaterials::GetPriority` отсутствовали → добавлены (`taskattack.cpp:101-112`, `taskgetmaterials.cpp:39-50`).
7. `TaskUpdateTerrain` получал `CHECK_ASSAULTS` → `EMERGENCY` (`taskupdateterrain.cpp:35`).

CRC/replay без изменений; 385 тестов зелёные.

## Фаза A — полный порт ИИ (по убыванию влияния на геймплей)

1. **Вес-таблицы + состав армии** (`WeightTable` ×18, `UpdateWeightTables`,
   `RebuildWeightTables`) — база всех решений ИИ.
2. **Выбор стратегии/высадки** (`SelectStrategy`, континенты, `SelectLandingSite`,
   детерминированный RNG).
3. **Производство** (`ChooseStrategic/GenericBuildOrders`, `PlanNextBuildJob`,
   заводы/армия, `RollTeamMissionSupplies`). — **закрыто в A.3** (кроме
   `RollTeamMissionSupplies`; см. ниже).
4. **Бой** (`EvaluateAssault`, `GetRequiredDamage`/`GetProjectedDamage`,
   census целей, `IsReconUnitAvailable`, `IsAttackUnderControl`).
5. **Исследования/апгрейды** (`DetermineResearchProjects`, `ChooseUpgrade`). —
   **закрыто в A.5** (см. ниже).
6. **Разведка и флот** (`TaskExplore`, `AttemptTransport`, морские задачи). —
   **закрыто в A.6** (см. ниже).

Каждый пункт — отдельная задача Разработчику (v4 Flash) со сверкой по
`aiplayer.cpp`/`task*.cpp` и фиксацией CRC/replay.

## Фаза A.3 — производство и стройка (закрыто)

Портировано (новый модуль `ai/build_orders.rs`, `ai/tasks/build.rs`):

- **Весовые потребители**: `GetWeightTable` (18 таблиц; `INVALID_ID` —
  композиция air defense + bomber + submarine + таблицы всех замеченных типов +
  `COMMANDO` на `OPPONENT_TYPE_EXPERT`), `GetFilteredWeightTable`
  (`0x01` — `STATIONARY`, `0x02` — `REGENERATING_UNIT`), `GetExtendedWeightTable`
  (alien + expert → только `COMMANDO`; прочий alien → таблица `ADUMP`; вода у
  стационарной цели → `CORVETTE`, на `AVERAGE`+ ещё `SUBMARNE`; недостижимые
  LAND/WATER-типы обнуляются через `IsSurfaceTypePresent`/`ZoneWalker`).
- **Заказы на стройку**: `AddBuildOrder`, `CheckReconnaissanceNeeds`,
  `GetMaxSpottedScan`, `ChooseStrategicBuildOrders`, `ProcessBuildOrders`,
  `ChooseGenericBuildOrders`. `AiPlayer::BeginTurn` строит
  `strategic_build_orders` и `generic_build_orders` (`aiplayer.cpp:2503-2504`);
  потребитель — `ChooseUpgrade` (A.5).
- **`PlanNextBuildJob`**: `GetUnitCount` (units + планы по приоритету),
  `CreateBuildings`, `CreateBuilding` (buildability, время миссии, ценз
  строителей `builder_count * 2 + 1`, один план на тип — замена
  `ClearPlannedBuildings`, поиск площадки), заводы по стратегии
  (`DEFENSIVE`/`SCOUT_HORDE` → LIGHTPLT, `TANK_HORDE`/`COMBINED_ARMS` → LANDPLT,
  `AIR` → AIRPLT, `SEA` → SHIPYARD, `ESPIONAGE` → TRAINHAL), гринхаусы/исследования,
  ремонтные цеха (`DEPOT`/`HANGAR`/`DOCK`/`BARRACKS`) и их ёмкость.
- **`CheckNeeds`** = `PlanNextBuildJob` → `UpdateMiningNeeds` (потребность в
  raw/fuel/gold по ставкам `cargo.cpp`, ёмкость шахт, `COMMTWR`) → `MININGST`.
  `EndTurn` менеджера — склады `ADUMP`/`FDUMP`/`GOLDSM` по заполнению.
- **Ассистенты**: `CheckPower` (баланс энергии, `POWERSTN`/`POWGEN`) и
  `CheckWorkers` (`HABITAT`); `TaskRadarAssistant` — порог времени миссии +
  «радара нет» (полный `EvaluateNeedForRadar` требует `AccessMap`).
- **Юниты по весам**: ветка фабрики из `TaskAttackReserve::AddUnit`
  (`taskattackreserve.cpp:136-164`) выполняется менеджером
  (`plan_unit_production`: `GetFilteredWeightTable(INVALID_ID, 3)` →
  `RollUnitType` → `TaskObtainUnits`); сам резерв (`TaskAttackReserve`) — A.4.
  `TaskKillUnit::FindVaildTypes` использует `GetExtendedWeightTable(target, 0x01)`.
- **Стартовые здания**: `AiPlayer::BeginTurn` регистрирует в менеджере
  платформы/мосты, все не-idle стационарные здания и строящих строителей
  (`aiplayer.cpp:2335-2355`); без этого `PlanNextBuildJob` не видел базу.

Осознанные отклонения (те же, что и раньше): площадки ищет `find_build_site`
(`AccessMap`-разметка P5/P7), `FindSiteForRadar`/`FindDefenseSite`/коннекторы не
портированы; производство юнитов размещено в менеджере до A.4.

CRC/дайджесты изменились (ожидаемо — ИИ строит иначе). Контрольные сценарии
(20 ходов, карта 28×28):

| Сценарий | `state_checksum` до → после | `replay_digest_crc` до → после |
|---|---|---|
| шахта + конструктор | `0x83cf` → `0x5853` | `0x3bf0` → `0x032f` |
| армия + замеченный враг | `0x3a33` → `0xde48` | `0x4816` → `0xd955` |
| завод (average) | `0xa88f` → `0xb557` | `0x9324` → `0xfc1e` |
| завод (expert) | `0xa88f` → `0xb557` | `0xaeef` → `0x59f0` |

Причина: другой состав задач (ассистенты, `CreateBuilding` заводов и шахт),
другие решения о стройке (`PlanNextBuildJob`/`UpdateMiningNeeds` вместо
эвристики по ходам) и новые вызовы RNG в `RollUnitType`; при одинаковом seed
путь решений расходится, как и ожидалось на этом этапе. `p7`/replay-векторы
(без ИИ) не изменились. Тесты: 274 unit + 136 интеграционных, все зелёные.


## Фаза A.4 — бой: резерв и наступление (в работе)

Портировано (модули `ai/attack.rs`, `ai/tasks/combat.rs`,
`ai/strategy.rs`, `ai/tasks/mod.rs`):

- **`TaskAttackReserve`**: пул `units`, `IsUnitUsable`, `AddUnit`
  (накопление и передача в ближайшую подходящую задачу — `Attack`/`KillUnit`),
  `Execute` (`AiAttack_EvaluateAssault` → `evaluate_attack` + `ChaseAttacker`),
  `EndTurn` (reload/repair/upgrade), `RemoveSelf`/`RemoveUnit`; задача создаётся
  в `AiPlayer::init_tasks` вместе с менеджером и оборонным резервом
  (`aiplayer.cpp:2183-2187`); резерв принимает только вооружённые мобильные
  юниты. Фабричная/строительная ветка `AddUnit`
  (`taskattackreserve.cpp:136-228`) оставлена в `TaskManageBuildings`
  (`plan_unit_production`, A.3), чтобы не дублировать производство.
- **`TaskAttack`**: `AssessEnemyUnits` (релевантность целей, добавление
  защитников через `IsDefenderDangerous`), `ChooseFirstTarget` (с ротацией
  у зоны атаки), `CopyTargets`/`RemoveTask`-очистка, `Init`/`GetCautionLevel`.
- **`EvaluateAttackReadiness`** и составные части: ценз вторичных целей
  (`GetRequiredDamage`/`GetProjectedDamage`), `IsReconUnitAvailable`,
  `IsAnyTargetInRange`, `IsAttackUnderControl`, `IsTargetGroupInSight`,
  `GetSafeDistances`, `UpdateReconUnit`/`FindReconUnit`/`RequestReconUnit`,
  `DetermineLeader`/`MoveUnits`, переходы
  WAIT → GATHER_FORCES → ADVANCE → NORMAL_SEARCH → ATTACK и обратно.
- **`TaskKillUnit`**: `UpdateDemand` (`required_damage`, `hits` с запасом 5/4,
  огонь защитников через `GetDefendersFire`), `GetProjectedDamage(attacker,
  target)` = `AiAttack_GetAttackPotential * ATTRIB_ROUNDS` + бонус за
  неподвижную/непоражаемую цель, `unit_damages` фиксируется при входе юнита,
  `GetNewUnits` (ближайшие подходящие юниты + запросы `TaskObtainUnits` по
  весам), `GetPriority` = база + `AiAttack_GetTargetFlags(nullptr, target,
  team)`.
- **`AiAttack_GetTargetFlags`** получил `Option<&UnitInfo>` (C++ `nullptr` для
  приоритета) и подключён в `TaskKillUnit::GetPriority`.
- **Наведение/штурм**: подход к цели идёт через
  `AiAttack_ChooseSiteForAttacker` (TaskAttack::MoveCombatUnit), а не шагом на
  клетку цели — иначе pathfinder не находил путь и отряд стоял.
- Исправлены два препятствия, без которых наступление не запускалось:
  `AiPlayer::DetermineAttack` читал замеченные юниты из `world.ai.players`,
  хотя на время `BeginTurn` игрок оттуда изъят (теперь из `self`);
  `TaskWaitToAttack` получил проверку дубликатов и условия
  `CheckReactions` (`taskwaittoattack.cpp:41-82`) — без этого штурм порождал
  тысячи задач ожидания.

Осознанные отклонения: нет `TransporterMap` (марш/перевозка),
`AiAttack_EvaluateAssault` целиком и слияния атак (`CopyTargets`);
`attack_zone_reached` определяется как «лидер в пределах дальности стрельбы»,
а не прибытие на клетку атаки; `TaskSupportAttack` при >5 вторичных целях не
создаётся; `GetTotalProjectedDamage` в `IsAttackUnderControl` использует
урон, зафиксированный при входе юнитов.

Контрольный сценарий (20 ходов, карта 24×24, красная база + 3 танка + скаут,
у зелёного здания 500 hits; `ai_init` + `ai_setup_strategy`):

| Показатель | До A.4 | После A.4 |
|---|---|---|
| `state_checksum` (пакет 45) | `0x0C63` | `0x0C63` |
| `replay_digest_crc` | `0x4592` | `0x47FC` |
| CRC снапшота (`crc16`) | `0x9971` | `0x63CC` |
| Задач ИИ в конце | 24 | 129 |
| Создано `TaskAttack` | 0 | 1 |

Причина: до A.4 `TaskAttack` в этом сценарии не создавался вовсе
(изъятый слот игрока в `DetermineAttack`), теперь создаётся, ведёт ценз целей
и запрашивает юнитов по весам — меняются состав задач и RNG-путь (броски
`RollUnitType` в запросах). `state_checksum` не изменился: пакет 45 несёт
состояние юнитов, а не задачи ИИ; `replay_digest`/снапшот включают AI-состояние.
`p7` (`mini_replay_matches_cpp_digest_bit_for_bit`) не изменился. Тесты:
279 unit + интеграционные, все зелёные.

## Фаза A.5 — исследования и апгрейды юнитов (закрыто)

Портировано (новый модуль `ai/research.rs`, подключение в `ai/strategy.rs`):

- **`DetermineResearchProjects`**: тема выбирается по минимальному
  `turns_to_complete` команды с поправками C++ — `RANGE` делится на 2,
  `SHOTS` умножается на `5 - (research_level % 5)`, `SPEED` — на 2; начальная
  тема — `ATTACK` (без поправок), `COST` не рассматривается. Каждый
  включённый исследовательский центр (`RESEARCH`, `ORDER_POWER_ON`, состояние
  не `ORDER_STATE_INIT`) переводится на выбранную тему через
  `ResearchMenu_UpdateResearchProgress(-1/+1)`: обновляются `allocation` и
  `turns_to_complete`. Ставки — константы `RESEARCH_TOPIC_FACTORS` (как и в
  остальном `max_core`).
- **`ChooseUpgrade`**: по стратегическим заказам A.3 выбирается самый дешёвый
  апгрейд (`TeamUnits_GetUpgradeCost`); generic-заказ заменяет выбор только
  если он вдвое дешевле, а после первой замены — строго дешевле текущего.
  Апгрейды `HITS`/`SPEED` пропускаются при текущем значении `UINT8_MAX`
  (узкая проверка C++); `upgrade_cost` — `INT16_MAX`, если ничего не выбрано.
- **`UpgradeUnitType`**: шаг — `TeamUnits_UpgradeOffsetFactor` по **базовому**
  значению атрибута (1/2/5/10); `HITS`/`SPEED` обрезаются до `UINT16_MAX`;
  копия текущих `UnitValues` получает `UpdateVersion`, `MarkAsNotInUse` и
  `AddAttribute`, затем заменяет `current_values` команды.
- **`ChooseInitialUpgrades`**: стартовая закупка (`ChooseStrategicBuildOrders(true)`
  + пустой generic-список, золото из `TeamMissionSupplies::team_gold`) — для
  будущего `RollTeamMissionSupplies`.
- **Жизненный цикл**: `AiPlayer::BeginTurn` строит `strategic_build_orders` и
  `generic_build_orders`, вызывает `ChooseUpgrade` и цикл покупки
  (`upgrade_cost <= team_gold`: списание золота, `stats_gold_spent_on_upgrades`,
  `UpgradeUnitType`, повторный выбор), затем `RegisterIdleUnits` и
  `DetermineResearchProjects` — порядок `aiplayer.cpp:2503-2525`. Сетевые
  пакеты 09/10 остаются за транспортным слоем (как и в остальном порте).

Контрольные сценарии (20 ходов; «research-only» — один `BeginTurn` без
экономики, чтобы центр оставался включённым):

| Сценарий | `state_checksum` до → после | `replay_digest_crc` до → после | CRC снапшота до → после |
|---|---|---|---|
| research-only (центр `SPEED` → `SHOTS`) | `0x2670` → `0x2670` | `0x50BA` → `0x081F` | `0x4C7F` → `0x8F34` |
| research + upgrades (центр + танк в стройке, 500 золота) | `0xDDD4` → `0xDDD4` | `0x139B` → `0x74D9` | `0xF63F` → `0xE837` |
| шахта + конструктор (контроль) | `0x8F32` → `0x8F32` | `0x68D2` → `0x68D2` | `0x6D79` → `0x6D79` |
| армия + замеченный враг (контроль) | `0xD2F1` → `0xD2F1` | `0x002C` → `0x002C` | `0x94D2` → `0x94D2` |

Причина: `state_checksum` (пакет 45) несёт только поля юнитов и не меняется —
апгрейды живут в текущих значениях команды, исследования — в темах команды;
`replay_digest`/снапшот включают золото команды,
`stats_gold_spent_on_upgrades`, темы исследований и `research_topic` юнитов.
В сценарии «research + upgrades» за 20 ходов потрачено 474 золота, 26
осталось; тема центра в нём не меняется (сценарий проверяет вклад апгрейдов в
CRC), переназначение темы покрыто сценарием «research-only» и интеграционным
тестом `begin_turn_moves_powered_research_centres_to_the_fastest_topic`.
`p7` (`mini_replay_matches_cpp_digest_bit_for_bit`) не изменился: в replay нет
ходов ИИ. Тесты: 289 unit + интеграционные, все зелёные (10 unit и 3
интеграционных — новые).

## Фаза A.6 — разведка и флот: `TaskExplore`/`TaskTransport` (закрыто)

Портировано (модули `ai/tasks/search.rs`, `ai/tasks/move_tasks.rs`,
`ai/tasks/mod.rs`, подключение в `ai/strategy.rs`; последняя фаза полного порта
ИИ).

### `TaskExplore` и `TaskSearchDestination`

- **`TaskAbstractSearch::EndTurn`** (`taskabstractsearch.cpp:79`) — общий
  жизненный цикл: готовым юнитам ставится `RemindMoveFinished`, повреждённые
  (`hits <= base_hits / 2`, противник `APPRENTICE`+) уходят в `TaskRepair`
  (`RemoveTasks` + `TaskRepair`), а при пустом списке юнитов и нулевом
  `requestors` создаётся `TaskObtainUnits` (`requestors++`).
  `BeginTurn` — это `EndTurn()`; `ChildComplete` уменьшает `requestors`.
- **`TaskExplore`**: флаги запросов — `SCOUT`; `AWAC`, `FASTBOAT` (Rust
  `Escort`), `SUBMARNE` при доступности постройки; `SUBMARNE` — с
  `OPPONENT_TYPE_AVERAGE`, `COMMANDO` (Rust `Infiltrator`) — с
  `OPPONENT_TYPE_EXPERT` (`taskexplore.cpp:36-46`). `IsUnitUsable` берёт только
  запрошенные типы, `SCOUT`/`FASTBOAT` — до трёх, остальные по одному.
  `ObtainUnit` выставляет запросы в порядке C++ (`SCOUT`, `AWAC`, `FASTBOAT`,
  `SUBMARNE`, `COMMANDO`).
- **Поиск цели** (`TaskSearchDestination`) выполняется синхронно в `Execute`:
  кольца Чебышёва вокруг юнита, первый подходящий сайт, затем продолжение по
  направлению от `point` задачи на `radius` шагов (`ATTRIB_SCAN` для
  разведки, `1` для `TaskSurvey`/`TaskFindMines`). Сайт фильтруется по
  `IsVisited` подкласса, доступности
  (`AccessModifier_EnemySameClassBlocks`) и карте урона
  (`damage_potential_map < 1`). Найденный сайт отдаётся `TaskMove`.
- **`TaskExplore::IsVisited`** (`taskexplore.cpp:108`): вода/земля по
  `SurfaceType` (для `FASTBOAT`/`SUBMARNE` — только вода, для остальных —
  только земля) и `INFO_MAP_EXPLORED` в `AiPlayer::info_map`; юнит, которому
  некуда идти, освобождается (`OnUnitReleased`: снятие флага типа +
  `ClearUnitTasksAndRemindAvailable`).
- **`TaskSurvey`/`TaskFindMines`**: та же механика `FindDestination`, свои
  `IsVisited` — бит команды в `CargoMap` и `AiPlayer::mine_map`
  (`tasksurvey.cpp:131`, `taskfindmines.cpp:92`); `TaskFindMines::BeginTurn`
  оценивает число «ценных» клеток с минами (карта урона) и просит
  дополнительных сапёров.

### `AttemptTransport` и `TaskTransport`

- **`AttemptTransport`** (`taskmove.cpp:370`): наземный юнит, которому
  `find_ground_path` не даёт маршрута, делит путь по воде. `transport_route`
  идёт по прямой от юнита к цели, находит последнюю проходимую клетку перед
  водой (`transport_waypoint` — посадка) и первую проходимую за ней
  (`passenger_destination` — высадка). Транспорт выбирается как в C++: `APC`
  (`CLNTRANS`) для пехоты/коммандос, если он есть у команды и клетка посадки
  не под наблюдением врага; иначе `SEATRANS`.
- **`TaskMove`**: после посадки юнит идёт к точке посадки и ждёт; признак
  «в трюме» — `ORDER_IDLE` + `parent_unit` транспорта (события
  `EventUnitLoaded/Unloaded` в порте нет). После высадки `TaskMove`
  продолжает путь к исходной цели.
- **`TaskTransport`** (`tasktransport.cpp`): `Init` создаёт
  `TaskObtainUnits` на тип транспорта (это и есть заказ `SEATRANS`/`APC`),
  `AddUnit` принимает транспорт, `ChooseNewTask` выбирает ближайшего клиента,
  `Execute` ведёт транспорт к воде у посадки, грузит пассажира
  (`ORDER_MOVE_TO_UNIT` + одношаговый путь, как `LoadUnit`) и к воде у
  высадки, выгружает (`ORDER_ACTIVATE` + `move_to`, как
  `TaskTransport_FinishTransport`), после чего освобождает транспорт и
  удаляет задачу. `IsNeeded` — «нет транспорта, но есть клиенты».
- **Флот**: `TaskExplore` запрашивает `FASTBOAT`/`SUBMARNE` (морская
  разведка), `TaskTransport` — `SEATRANS`; строительство идёт через
  `TaskCreateBuilding` (`SHIPYARD` — из `PlanNextBuildJob` для `SEA`), наём
  боевых кораблей — через весовые таблицы (`GetFilteredWeightTable`,
  `TaskAttackReserve`, `TaskKillUnit`), морская разведка атак — `FASTBOAT`
  (`UpdateReconUnit`).

Осознанные отклонения:

- кольцевой обход вместо спиральных курсоров `TaskSearchDestination` (набор
  кандидатов и порядок по радиусу те же);
- нет `TransporterMap`: точка остановки транспорта — ближайшая проходимая для
  него клетка у посадки/высадки, а не клетка, найденная `TransporterMap`;
- `AIRTRANS` не используется потоком переправы (в C++ он предпочтительнее,
  если построен);
- при занятой клетке высадки подбирается соседняя свободная (в C++ —
  `AiPlayer::ClearZone`);
- `FASTBOAT` добавлен в запросы `TaskExplore`: в C++ конструктор его читает в
  `ObtainUnit`, но никогда не выставляет (`taskexplore.cpp:35-45`) — здесь
  реализовано намерение, иначе морская разведка не запрашивается.

### Проверка

| Сценарий (20 ходов) | `state_checksum` до → после | `replay_digest_crc` до → после | CRC снапшота до → после |
|---|---|---|---|
| «море»: канал, танк + `SEATRANS`, цель за водой | `0x9D30` → `0x0101` | `0x4E4E` → `0x5D84` | `0x925F` → `0xCDE8` |
| «земля»: конструктор + скаут, 24×24 | `0x2684` → `0x45C9` | `0x6D92` → `0x0815` | `0x0798` → `0xA9D1` |

Причина: `TaskExplore` больше не удаляет себя при пустом списке юнитов, а
запрашивает разведчиков (`SCOUT`/`AWAC`/`FASTBOAT`/`SUBMARNE`), поэтому
меняются состав задач (62 → 85 и 36 → 40 в сценариях), стройка (заводы под
разведчиков) и путь решений ИИ; в «земля»-сценарии скаут уходит с (11,9) на
(3,2). `p7` (`mini_replay_matches_cpp_digest_bit_for_bit`) не изменился: в
replay нет ходов ИИ. Тесты: 294 unit (5 новых — `transport_route` и выбор
транспорта) + интеграционные, все зелёные (2 новых в `ai_a6.rs`: разведка и
переправа). Два утверждения `ai_p6.rs` расширены под поведение порта:
строитель может стоять на площадке (без `TaskMove`) и `AwaitTapePositioning`
считается фазой стройки.

## Фаза 5 — интеграционные сценарии ИИ (AI CRC)

Закрепление порта A сквозными сценариями (`max-brh-qa/plans/engine-coverage-plan.md`
§3, фаза 5): `max_core/tests/phase5_ai_*.rs` и общий харнесс
`max_core/tests/support/phase5.rs`. Каждый сценарий: база ИИ (RED,
`TEAM_TYPE_COMPUTER`) + пассивная база противника (GREEN, `TEAM_TYPE_PLAYER`) →
N ходов через машинку ходов ядра (`begin_round` → `next_team` → `end_round`;
`next_team` сам выполняет `GameManager_ManageEconomy` и `Ai_BeginTurn`, поэтому
`ai_begin_turn` повторно не вызывается) → ожидаемые задачи/юниты/CRC. Задачи,
живущие внутри хода (`TaskAttack`, `TaskKillUnit`, `TaskMove`, резервы),
сэмплируются на каждом тике (`AiObservation`); устойчивое состояние (юниты,
золото, темы исследований, digest'ы) читается на границе хода.

### Сценарии по областям ИИ

| Файл | Область | Что доказывает |
|---|---|---|
| `phase5_ai_strategy.rs` | A.2, A.1 | маппинг клан→стратегия в `init_tasks` (все 8 кланов); force-стратегия (`menu_team_strategy_setting`) применяется только при ненулевом score, иначе — взвешенный бросок; `SelectStrategy` расходует RNG (тот же seed → та же стратегия и тот же хвост RNG); все 18 вес-таблиц заполнены, `UpdateWeightTables` умножает веса ровно своих типов во всех таблицах (`RebuildWeightTables`, факторы 10/5/3/2); `GetFilteredWeightTable(0x01)` убирает `STATIONARY`; стратегия и таблицы входят в снапшот |
| `phase5_ai_production.rs` | A.3 | TankHorde с LIGHTPLT планирует `TaskCreateBuilding(HeavyVehiclePlant)` и не спешит с AIRPLT/SHIPYARD/TRAINHAL; голая база за 14 ходов отдаёт `ORDER_BUILD` строителю и достраивает MININGST; `plan_unit_production` заказывает TANK с LANDPLT по весам (`GetWeightTable(INVALID_ID)` + таблица замеченного танка) и молчит при пустом складе комплекса |
| `phase5_ai_combat.rs` | A.4 | замеченный ключевой объект → `TaskAttack` + `TaskKillUnit` + `TaskAttackReserve`, `TaskDefenseReserve` накапливает армию (3 танка), объект получает урон; без засветки атак нет и урона нет; `TaskAttack::target_team` — команда противника |
| `phase5_ai_research.rs` | A.5 | `ChooseUpgrade` + цикл покупки тратят золото команды (`gold` падает, `stats_gold_spent_on_upgrades` растёт, ATTACK танка в `current_values` растёт); без золота не покупается ничего; `DetermineResearchProjects` переводит включённый центр на быстрейшую тему (RANGE) и ведёт `allocation`; выключенный центр тему не меняет |
| `phase5_ai_recon.rs` | A.6 | `TaskExplore` создаётся, запрашивает SCOUT/AWAC/FASTBOAT/SUBMARNE, отдаёт `TaskMove`, разведчик уходит с места и увеличивает `info_map`; доступный разведчик принимается задачей |
| `phase5_ai_determinism.rs` | D | каждый сценарий прогоняется дважды: `snapshot_bytes`, `state_checksum`, `replay_digest_crc`, `state_digest` совпадают и равны закреплённым значениям; прогон продолжается с `clone` бит-в-бит; шесть сценариев дают разные digest'ы |

### Детерминизм (D)

Для одного seed прогон **бит-в-бит**: два прогона сценария дают одинаковый
`snapshot_bytes` (включая задачи, напоминания и карты ИИ), `state_checksum`
(пакет 45), `replay_digest_crc` и `state_digest`. Прогон, продолженный с `clone`,
совпадает с непрерывным. Вопрос владельца о «той же стратегии, другом
seed-пути» остаётся открытым: тесты фиксируют только равенство для одного seed.

### AI CRC сценариев

| Сценарий | Ходы | `state_checksum` | `replay_digest_crc` | `state_digest` (снапшот) |
|---|---|---|---|---|
| `strategy` (A.2: клан AyersHand → MISSILES) | 6 | `0x782A` | `0x7E20` | `0xCFAC` |
| `production` (A.3: голая база, стройка) | 12 | `0x7682` | `0x0404` | `0xDE5E` |
| `factory` (A.1/A.3: замеченный танк → LANDPLT заказывает TANK) | 4 | `0x0A68` | `0xC68B` | `0xF037` |
| `combat` (A.4: замеченный TRAINHAL, штурм) | 6 | `0x9970` | `0xF074` | `0xA3DE` |
| `research` (A.5: апгрейды + включённый центр) | 4 | `0x3936` | `0xE7DE` | `0x718D` |
| `recon` (A.6: разведчик) | 8 | `0xC4CB` | `0xBC19` | `0x0784` |

При изменении ИИ таблицу обновлять здесь; значения закреплены константами
`*_CRCS` в `phase5_ai_determinism.rs`.

**2026-11-27, перепин пиксельного движения (дефект «дёрганое движение»):**
симуляция теперь идёт **пикселями** в темпе бюджета: `UnitInfo::Move`-порт
(`unit_order::unit_move`) двигает `x/y` на 4-5 целых пикселей за проход
(`fast_movement` — 8-9), обновляет `grid = x >> 6` при пересечении границы клетки
и завершает клетку на её центре (`SetPosition`); воздушный путь размазывает шаг
`AirPath` (16 px) на несколько тиков через `game::AirCredit`
(`unit_order::air_path_execute`). Бюджет (`DRAIN_UNITS_PER_TICK`,
`MOVEMENT_CELLS_PER_SECOND`) остаётся 4 клетки/с и по-прежнему вне снапшота, но
теперь списывается по факту пикселей. Промежуточные `x/y` — поля снапшота; кроме
них, у движущегося юнита в фиксированный момент раунда отличаются `moved`,
`in_transit`, а при пересечении границы — `grid`. Поэтому `recon` переснял все три
дайджеста (разведчик в пути на границе раундов). Остальные сценарии не изменились:
`production` после той же правки совпал с прежним пином (строители стоят), у
`factory`/`combat`/`research`/`strategy` маршруты к границам раундов не доходят
до смены клетки. Раскладка снапшота не менялась — бюджет и фаза подшага вне него
(см. `the_movement_budget_is_not_part_of_the_snapshot`).

**2026-11-27, перепин темпа движения (рассинхрон движка и рендера):** симуляция
сама идёт в визуальном темпе — постоянный per-unit бюджет движения
(`max_core::MOVEMENT_CELLS_PER_SECOND`, `DRAIN_UNITS_PER_TICK`, грант/списание в
`GameState::tick` вокруг `process_orders`) выдаёт клетку раз в 15 тиков при 60 Гц
и в **активном** ходу, а не только при закрытии хода. Раньше сценарии ИИ
проходили клетку за тик, поэтому после фиксированного числа раундов юниты стоят
на других клетках: сдвигаются `grid`/`speed`/`path`/состояния заказов, входящие
в снапшот. `strategy`, `factory`, `recon` пересняли все три дайджеста;
`production` — только `state_digest` (позиции строителей; пакет 45 и replay не
зависят от позиций), `research` — `replay_digest_crc`/`state_digest`
(`state_checksum` `0xCC41` прежний: в списке юнитов хватает одного и того же
набора). `combat` не изменился: атакующий не успевает дойти до цели за
фиксированные раунды. Раскладка снапшота не менялась — бюджет вне него (см.
`the_movement_budget_is_not_part_of_the_snapshot`).

**2026-11-29, перепин учёта потерь (отчёт `Casualties`):** `UnitsManager_DestroyUnit` (`units_manager.cpp:2233-2272`) теперь считает уничтоженные юниты и их груз в `CTInfo::casualties` — таблицу вкладки `Casualties` отчёта (`ReportMenu::DrawCasualties`, `reportmenu.cpp:732-785`), которая раньше всегда была пуста (`destroy_unit` — `TODO(P3): … loss statistics`). Счётчики входят в снапшот (`TeamInfo`), поэтому в сценарии `combat`, где юнит погибает, меняются `replay_digest_crc` и `state_digest`, а `state_checksum` (`GameManager_GetUnitListChecksum`) их не покрывает и не меняется. Единицы: `access::count_destroyed_casualties`, тесты — `max_core::access::tests::build_clearing_counts_the_casualties_of_a_destroyed_unit`, `…::a_destroyed_transport_counts_its_held_units` и `max_app/tests/reports.rs::a_destroyed_unit_fills_the_casualties_report`.

**2026-11-26, перепин темпа анимации взрывов (дефект 1 ручного прогона):** `progress_explosion` (unit_order.rs) теперь листает кадр раз в **пять** шагов симуляции вместо двух (EXPLOSION_FRAME_STEPS), как в оракуле `UnitsManager_ProgressExplosion` (units_manager.cpp:4030-4036) при тике 42 мс (game_manager.cpp:5103, 	imer.h:27) и шаге порта 60 Гц. Следствия: эффекты (HITEXPLD/LNDEXPLD/…, частицы `RKTSMOKE`/`TRPBUBLE`) живут дольше в шагах, поэтому `ORDER_STATE_ATTACK_PENDING` дольше ждёт окончания анимации попадания — в `factory` и `combat` сдвигаются все три дайджеста (`state_checksum` тоже: `moved`/`image_index` входят в снапшот). Валлидность по `max_core/tests/phase2_frames.rs` (13 кадров `LNDEXPD` = 65 шагов).

**2026-11-25, перепин видимости (дефект sentry-реакции):** `update_map_status_unit`
(`ai/threat.rs`) теперь выполняет пропущенную часть `Access_UpdateMapStatus`
(`access.cpp:762`) — проход видимости самого юнита: `Access_DrawUnit`
(`access.cpp:691`) со `UnitInfo::Draw` (`unitinfo.cpp:2842`) для клетки вне скана.
Юнит, оказавшийся в уже просканированной клетке (перемещение,
высадка), в C++ засвечивается сразу; без этого прохода `visible_to_team`
оставался `false`, и `UnitsManager_ShouldAttack` (`units_manager.cpp:4623`)
отклонял цель — sentry не реагировал. Следствия: `factory` и `combat`
переснимают `state_digest` (враг попадает в `Ai_UnitSpotted` на шаге развёртывания,
а не на явном `Access_UpdateVisibilityStatus`), `state_checksum` и
`replay_digest_crc` не изменились. Регресс-тест:
`max_core/tests/sentry_reaction.rs`.

**2026-11-24, перепин экономики (дефект 3 ручного прогона):** экономика команды
перенесена на **начало её хода** в порядке оракула
`GameManager_ManageEconomy` → `GameManager_ProgressBuildState`
(`game_manager.cpp:2058`, `:8183`): сначала начисляется добыча/распределяется
запас комплекса и списывается сырьё мобильных строителей, затем завод платит из
**уже начисленного** запаса и продвигает/завершает стройку. Раньше
`progress_build_state` для всех команд шёл в `finish_turn` (закрытие раунда) —
**до** `manage_economy` следующего хода, поэтому нехватка определялась по
прошлому запасу. Дополнительно `GameManager_RefreshOrders` (начисление добычи +
проверка нехватки) теперь выполняется при применении пакета 06 — в момент
окончания хода. Плюс порт **Path-постройки** инженера (`GameManager_PathBuild` →
`UnitsManager_BuildNext`): цепочка построек идёт по клеткам маршрута, что меняет
число юнитов в сценариях ИИ. Отсюда перепин `state_checksum`/digest'ов;
`research` не изменился (в его сценарии экономика не доходит до порога).

**2026-11-24, перепин `research`:** порт `UnitsManager_SetInitialMining` перенесён
в `GameState::spawn_unit` (`units_manager.cpp:2452-2454`): теперь **любая**
развёрнутая шахта — в том числе построенная в партии — получает стартовую
аллокацию и `POWER_ON`, а не остаётся с `0/0/0` (дефект 2 ручного прогона 1.2).
В сценарии `research` шахта исследовательского комплекса впервые начинает давать
топливо с первого хода, поэтому `replay_digest_crc` и `state_digest` изменились
(`0x0CA2 → 0x6407`, `0xADC0 → 0x38C5`). `state_checksum` (пакет 45) не зависит
от счётчиков добычи и остался `0xCC41`. Фикстура `add_research_lab` теперь
пишет `raw/fuel/gold/total_mining` согласованно (10 топлива, сумма 10).

**2026-11-24, перепин `production` — починка стройки ИИ (БЛОКЕР ручного
прогона):** см. раздел «Починка стройки ИИ» ниже. `state_checksum` (пакет 45) и
`replay_digest_crc` не изменились — набор юнитов в сценарии тот же; `state_digest`
изменился (`0x2804 → 0x4901`), потому что снапшот несёт список задач ИИ: база
теперь регистрирует свои здания в `TaskManageBuildings::units` и планирует
LIGHTPLT через `PlanNextBuildJob`.

## Починка стройки ИИ (2026-11-24)

Ручной прогон: «ИИ не строит ничего (сломаны все стратегии)» и «построил радар
поверх завода лёгких машин». Диагностика — сценарий 20–30 ходов (база ИИ +
пассивная база противника, `support/phase5.rs`) с печатью `TaskManageBuildings`
и планов `TaskCreateBuilding` на каждой границе хода.

### Что именно было сломано

1. **Здание не доходило до менеджера базы.** `TaskManageBuildings::units` —
   единственный вход стратегической ветки `PlanNextBuildJob`
   (`taskmanagebuildings.cpp:1011`: при пустом списке функция сразу возвращает
   `false`). Список наполняется только `AiPlayer::AddBuilding` в `need_init`
   (`aiplayer.cpp:2343-2348`) и передачей из `TaskCreateBuilding::Finish` —
   `AddUnit(*building)` (`taskcreatebuilding.cpp:326-334`). В порте второго
   вызова не было: `create_building_finish` чистил задачу и удалял себя.
   Итог: ИИ доводил до конца первую шахту и **больше не планировал ничего** —
   ни LIGHTPLT, ни LANDPLT, ни AIRPLT/SHIPYARD/TRAINHAL, ни HABITAT/GREENHSE/
   RESEARCH; «сломаны все стратегии» = недостижима общая ветка после этого
   стража.
2. **`CheckMaterials` считал не то.** Оракул требует, чтобы **собственный груз
   строителя** покрывал всю постройку: `BuildMenu_GetTurnsToBuild(unit_type) *
   Cargo_GetRawConsumptionRate(builder, 1)`, плюс ветку резерва
   `TaskManager_NeedToReserveRawMaterials` (`taskcreatebuilding.cpp:1033-1086`).
   Порт сравнивал **сумму raw комплексов** с фиксированными 10. Пока комплекс
   пуст (нет склада, шахта без питания) — строитель навсегда застревал в
   `CREATE_BUILDING_STATE_GETTING_MATERIALS`, оставаясь привязанным к задаче:
   другие постройки не могли получить строителя, и база вставала. Оракул в этом
   состоянии отправляет строителя за сырьём (`TaskGetMaterials`,
   `:1070-1078`) — в порте этого вызова не было.
   Родственная ошибка: `need_to_reserve_raw_materials` использовал собственную
   таблицу «потребления» (шахта «потребляет» 2), а не
   `Cargo_GetRawConsumptionRate(type, 1)` (`ai.cpp:434`).
3. **Площадка стройки не проверяла занятость.** `find_build_site` в
   `ai/tasks/create.rs` проверял только проходимость (`is_valid_building_site`),
   но не хеш клеток: клетка с юнитом возвращалась как свободная. Вторая ошибка —
   два плана одного хода могли выбрать одни и те же клетки. Оракул для этого
   строит карту стройки: `ClearBuildingAreas` (стационарные здания) +
   `ClearPlannedBuildings` (футпринты других `TaskCreateBuilding`,
   `taskmanagebuildings.cpp:261-374`). Итог ручного прогона: радар планировался
   на клетку будущего LIGHTPLT и после его постройки вставал сверху; порядок
   проверок на старте стройки занятую клетку тоже не отсекал.

### Когда сломалось

Регрессии от `3ab9aec` (тайминг ресурсов) и `bef1592` (резерв энергии) **нет**:
на родителе `3ab9aec` (`02939f1`) сценарий ведёт себя так же — ИИ строит первую
шахту и встаёт (проверено прогоном того же сценария на обеих ревизиях). Обе
причины живут в порте ИИ с начального порта: `check_materials`-упрощение и
отсутствие передачи здания появились до переименования `max-rust → max-brh`
(`bb3c0cd`). Правки экономики лишь сдвинули тайминг: на `02939f1` шахта
достраивается на 7-м ходу, на `6aee166` — на 8-м (завод платит из уже
начисленного запаса), поэтому CRC ИИ и перепинивался — это законное изменение,
а не поломка стратегий. Уровень сложности на блокер не влияет: на
`Apprentice`/`Average`/`Expert` картина одинаковая (после починки все 9
стратегий строят LIGHTPLT, часть — LANDPLT/HABITAT).

### Исправления (файл:строка)

| Что | Оракул | Порт |
|---|---|---|
| передача готового здания менеджеру | `taskcreatebuilding.cpp:326-334` (`Finish` → `AddUnit`) | `ai/tasks/create.rs::create_building_finish` |
| `CheckMaterials` по грузу строителя + ветка резерва | `taskcreatebuilding.cpp:1033-1086` | `ai/tasks/create.rs::check_materials` |
| ставка потребления raw | `cargo.cpp:140` (`Cargo_GetRawConsumptionRate`) | `ai/tasks/create.rs::need_to_reserve_raw_materials` |
| запрос сырья строителю | `taskcreatebuilding.cpp:1070-1078` (`TaskGetMaterials`) | `ai/tasks/create.rs::create_building_request_materials` |
| доставка сырья со склада/грузовика | `taskgetresource.cpp:24-135`, `taskgetmaterials.cpp:99-211` | `ai/tasks/misc.rs::get_materials_end_turn` / `do_transfer` / `find_source_building` / `find_truck` |
| площадка: занятые клетки + планы базы | `taskmanagebuildings.cpp:261-374` (`ClearBuildingAreas`/`ClearPlannedBuildings`) | `production.rs::find_build_site_excluding` / `site_is_free_except` / `construction_utilities_at`, `ai/tasks/create.rs::find_build_site_for_task` / `planned_build_footprints` |
| проверка площадки на старте стройки | `taskcreatebuilding.cpp:822-845` (пере-поиск площадки) | `ai/tasks/create.rs::create_building_begin` |

Тесты: `max_core/tests/ai_build_chain.rs` (4 сценария: регистрация зданий и
LIGHTPLT; доставка сырья со склада; отсутствие пересечений планов и построек;
стройка при пустом комплексе). Все четыре падают на ревизии до правок и
проходят после.

### Отладка: `--no-fow`

Наблюдение за ИИ «в покое» — режим без тумана войны: флаг `--no-fow` (UI) или
строка `no_fow=1` в `preferences.ini`. Это **только представление**: рисуются
все юниты (`render`, `overlays`), миникарта без затемнения неисследованных
клеток (`panels::draw_minimap`), точки юнитов на миникарте — все. Состояние
симуляции и CRC не меняются (в отличие от `AiState::all_visible`, который
входит в дайджест).

### Наблюдения, зафиксированные сценариями (не правки порта)

1. `Access_UpdateMapStatus` не сканирует `ORDER_IDLE` (`access.cpp:762`), поэтому
   сценарии ставят наблюдателя в `ORDER_SENTRY` и пересчитывают обзор
   `Access_UpdateVisibilityStatus` — как после высадки. Заспавненный без приказа
   юнит не даёт засветки; это поведение C++, а не дефект порта.
2. `plan_unit_production` катит тип из составной таблицы
   `GetFilteredWeightTable(INVALID_ID, 3)` (air defense + bomber + submarine +
   таблицы замеченных типов): без замеченного врага у тяжёлого завода нет
   кандидатов на постройку, и производство юнитов не стартует. Сценарий `factory`
   фиксирует это как предусловие (замеченный танк → таблица `tanks` → TANK ×10
   для TankHorde).
3. `ProductionManager_OptimizePowerProduction` включает POWERSTN по формуле
   `(demand + 6 - 3) / 6`, т.е. при спросе меньше трёх станция не включается;
   одному исследовательскому центру нужны генераторы (в сценарии — три), иначе
   экономика выключает центр, и `DetermineResearchProjects` его пропускает
   (негативный контроль в `phase5_ai_research.rs`).
4. `GameManager_ManageEconomy` пересчитывает склад комплекса из его состава
   (`Access_UpdateResourcesTotal`), поэтому ручная запись `Complex::raw/fuel`
   перед ходом бесполезна: сценарии ставят в комплекс реальные склады
   (ADUMP/FDUMP) либо руду/топливо под шахту.

## Открытые вопросы владельца

- Требование к детерминизму бит-в-бит ИИ (п. 8) — цель или допустимо «та же
  стратегия, но другой seed-путь» до полного порта?
- Порядок фаз A: рекомендуемый — по списку выше (вес-таблицы → стратегия →
  производство → бой → исследования → разведка/флот).

## 2026-12-01 — диагональный шаг юнитов: ИИ-наблюдаемый сдвиг

Найден и исправлен дефект движения (unit_order::unit_move): на **диагональном**
шаге растр-пиксель при пересечении границы попадает ровно на общий угол четырёх
клеток, и перепроверка занятости клетки входа по `x >> 6`/`y >> 6` брала
**боковую** клетку вместо цели шага. Если в боковой клетке стоял юнит (у инженера
и инфильтратора на старте базы — почти всегда), приходил
`BlockedOnPathRequest`: маршрут сбрасывался, пиксель откатывался в центр
клетки — «юнит дёргается и остаётся на месте». Теперь клетка входа — цель шага
(`grid + DIRECTION_OFFSETS[angle]`), т.е. ровно то, что проверил
`GroundPath::Execute` (`groundpath.cpp:264-319`) перед переходом.

**Влияние на ИИ (ожидаемое, поведение):** строители и боевые юниты ИИ больше не
застревают на диагоналях, поэтому их позиции и момент завершения построек
сдвигаются. Наблюдаемо в `scripts/save-load.qa`: после хода ИИ (раунд 4) новых
построек нет — `units=20` вместо `units=21` (1×1 `MaterialStorage`
завершается на ход позже; юниты не теряются, save/load возвращает те же 20).
Утверждение перепинено, разбор — `max-brh-qa/plans/golden-triage.md`
(раздел 2026-12-01). `snapshot`/CRC сценариев ИИ: `recon` не перепинивался —
его трасса от диагонального шага не зависит (маршруты прямые), полный прогон
`nextest -p max_core -p max_app --no-default-features` — 1002 + 1301 тестов
зелёные.

Регрессия закреплена `max_core/tests/diagonal_movement.rs`: инженер и
инфильтратор проходят диагональный маршрут при занятой угловой клетке.

## 2026-12-01 — конец хода: юнит с назначенным маршрутом идёт по нему в конце хода

**Симптом (ручной прогон).** Юнит с проложенным маршрутом не идёт по нему в
конце хода, если игрок его не двигал; при этом после смены команды (ход
противника) юнит «оживает» и начинает движение.

**Оракул.** `GameManager_ProcessTick` (`game_manager.cpp:5181`) выполняет
`UnitsManager_ProcessOrders` только при `GameState != GAME_STATE_11_TURN_ACTIVE`,
а закрытие хода — цикл

```c
while (Access_AreTaskEventsPending()) {
    GameManager_ProgressTurn();     // один ProcessTick(false)
}
```

в `GameManager_TeamTurnTurnBased` (`game_manager.cpp:488-490`) и
`GameManager_TeamTurnConcurrent` (`:549-558`, «Waiting for units to finish
moving»). Предикат `Access_AreTaskEventsPending` (`access.cpp:2270-2306`)
перечисляет **каждый приказ движения, чьё состояние не
`ORDER_STATE_EXECUTING_ORDER`**:

```c
((*it).GetOrder() == ORDER_MOVE && (*it).GetOrderState() != ORDER_STATE_EXECUTING_ORDER) ||
((*it).GetOrder() == ORDER_MOVE_TO_UNIT && ...) ||
((*it).GetOrder() == ORDER_MOVE_TO_ATTACK && ...)
```

то есть не только уже идущий маршрут (`path` + `IN_PROGRESS`), но и только что
отданный приказ (`ORDER_STATE_INIT`, пути ещё нет — `GameManager_SetUnitOrder`,
`game_manager.cpp:4152-4194`), и ожидание пути (`NEW_ORDER`/`MOVE_GETTING_PATH`/
`ISSUING_PATH`). Каждый проход цикла — `ProcessTick` → `UnitsManager_ProcessOrders`
→ `UnitsManager_ProcessOrderMove` (`units_manager.cpp:2672`) →
`UnitInfo::ExecuteMove` (`unitinfo.cpp:1633`) → `GroundPath::Execute`
(`groundpath.cpp:210`), который тратит `speed` (`Paths_CalculateStep`,
`paths.cpp:292`: клетка 4 четверть-очка = 1 очко, диагональ 1.5) и при
`speed == 0`/блокировке ставит `ORDER_STATE_EXECUTING_ORDER`
(`groundpath.cpp:329-396`) — остаток маршрута сохраняется до нового приказа.

**Модель хода (сверка с оракулом).** `GAME_STATE_11_TURN_ACTIVE` выставляется в
`GameManager_UpdateGui` (`game_manager.cpp:2423`) и снимается вызовом
`GameManager_ProgressBuildState` (`:2456` для игрока, `:2469` для компьютера) →
`GAME_STATE_8_IN_GAME` (`:8206`) ещё **до** интерактивного цикла
`while (GameState == GAME_STATE_8_IN_GAME) GameManager_ProgressTurn()`
(`:2515-2517`). Значит оракул обрабатывает приказы и в ход игрока (одиночный
клик двигает юнита сразу), а `TURN_ACTIVE` гейтит только подготовку хода; запись
в `PLAN.md` «приказы исполняются в конце хода» к целому ходу не относится, и
отдельной задачи модели хода не требует. Отличие конца хода — именно дренаж
`Access_AreTaskEventsPending`.

**Корень.** Порт ожидал только `UnitInfo::route_pending` (путь +
`IN_PROGRESS`/`IN_TRANSITION`), поэтому приказ в `INIT` не держал ход открытым:
`end_local_turn` сразу проводил машину хода, команда применялась следующим тиком
и исполнялась уже в ходу следующей команды. Это путь приказа 08/P3
`ORDER_MOVE`/`INIT` — групповая атака (`hud::build_group_move_order`) и
воздушный юнит (`hud::build_air_move_order`); одиночный наземный клик идёт
пакетом 38 (`IN_PROGRESS`) и не затрагивался.

**Исправление.** `GameState::task_events_pending` (`game.rs`) повторяет
часть предиката оракула, отвечающую за движение: `has_move_order() && state !=
ExecutingOrder` плюс прежний `route_pending` (путь строителя). Дренаж
`ClosingTurn` теперь запрашивает путь и проходит маршрут с остатком `speed` в
конце хода — теми же правилами, что и при движении в свой ход, и одинаково в
Turn Based и в комбинированном (реальном) режиме: обе ветки закрывают ход через
`GameUniverse::end_local_turn`. Область ожидания — прежняя, только юниты
закрывающейся команды (чужие приказы не должны держать ход); остальные ветви
предиката оракула (fire/explode/activate/tape/scaling, `INIT` приказа, не являющегося
движением, списки отложенных реакций) оставлены обычному тику.

**CRC.** Канонические байты и digest меняются только для сценария, где у
закрывающейся команды оставался неприменённый приказ движения: маршрут
проходится в конце хода, а не в ходу следующей команды. Пины фазы 5
(`phase5_ai_determinism`: `factory`/`combat`/`research`/`recon`/…) **не
перепинивались** — полный прогон `nextest -p max_core -p max_app` зелёный,
digest'ы не сдвинулись. Golden QA (`move-input`, `sp-tb`, `ai-turn`, …)
перепроверен сверкой с прежними прогонами: кадры не изменились (0 пикселей).

**Регрессия закреплена:**
* `max_core/tests/end_turn_movement.rs` —
  `a_pending_move_order_is_executed_at_the_turn_end` (приказ 08/P3 `INIT`,
  юнит проходит 4 клетки на 4 очка в конце хода; при регрессе падает с
  «four cells east at the turn end»),
  `a_pending_move_order_without_speed_does_not_advance` (нет очков — стоит,
  маршрут сохранён),
  `a_pending_move_order_is_not_executed_during_the_next_team_turn` (маршрут
  длиннее запаса: прошли 2 клетки в конце хода, остаток не идёт в ходу
  противника),
  `a_pending_move_order_of_a_combined_turn_is_executed_at_the_turn_end`
  (реальный режим `SimultaneousMoves`);
* `max_core/src/game_tests.rs::the_turn_close_predicate_covers_pending_move_orders`
  — предикат: `INIT`/`NEW_ORDER`/`MOVE_GETTING_PATH`/`ISSUING_PATH` держат ход
  открытым, `EXECUTING_ORDER` — нет, чужой приказ — нет, путь строителя — да.

## 2026-12-01 — дренаж конца хода не сбрасывает маршрут, Shift-маршрут, рука над UI, атака своих

Четыре правки по ручному прогону владельца. Общий признак №1: в конце хода
маршрут юнита **сбрасывался** вместо прохода — регрессия от `32a233ce`
(дренаж `ClosingTurn` начал обрабатывать приказы движения в фазе
`GAME_STATE_9_END_TURN`).

### 1. Конец хода: маршрут проходится, а не очищается

**Симптом.** Юнит с назначенным маршрутом останавливается на первой клетке
(или вообще не идёт), путь исчезает, стрелки маршрута пропадают — «путь просто
сбрасывается в конце хода».

**Оракул.** `GroundPath::Execute`, ветка недоступной клетки маршрута
(`max-cpp-port/src/groundpath.cpp:398-427`):

```c
if (unit->GetOrder() == ORDER_BUILD ||
    UnitsManager_TeamInfo[unit->team].team_type == TEAM_TYPE_ELIMINATED ||
    (GameManager_GameState == GAME_STATE_9_END_TURN && GameManager_TurnTimerValue == 0)) {
    unit->BlockedOnPathRequest();          // маршрут сбрасывается
} else if (... || Paths_RequestPath(unit, AccessModifier_SameClassBlocks)) {
    unit->SetOrderState(ORDER_STATE_NEW_ORDER);   // перезапрос пути, идём дальше
}
```

`GameManager_TurnTimerValue` — часы хода (`settings["timer"]`, по умолчанию 180 с;
`game_manager.cpp:3893-3915`), при выключенном лимите и по истечении — 0.

**Корень.** В порте (`unit_order.rs`, `ground_path_execute`) конъюнкция часов была
потеряна: условие сводилось к `game_state == EndTurn`. Дренаж закрытия хода —
единственное место, где эта фаза выставлена, поэтому **любая** недоступная клетка
маршрута в конце хода сбрасывала маршрут (`BlockedOnPathRequest`: `path = None`,
`orders = AWAIT`), тогда как оракул в обычном (не истёкшем) ходе запрашивает новый
путь и продолжает движение. Воспроизведение (тест
`a_blocked_route_cell_at_the_turn_end_is_re_routed_not_dropped`): танк с маршрутом
на 4 клетки и 4 очками, свой юнит на второй клетке — до правки танк входил в одну
клетку и терял остаток маршрута с 3 очками хода.

**Исправление.**
* `GameState::turn_timer_zero()` — порт `GameManager_TurnTimerValue == 0` для
  закрывающегося хода: флаг лежит в `ClosingTurn` (вне снапшота/CRC, как и сам
  дренаж), его выставляет приложение (`GameUniverse::end_local_turn_timed_out` из
  `App::local_clock`: `setup.timer == 0 || timer_left <= 0`);
* `ground_path_execute` использует полное условие оракула: при обычном закрытии хода
  клетка перезапрашивается (`NewOrder`), юнит продолжает маршрут в дренаже; при
  нулевых часах — `BlockedOnPathRequest`, как в оракуле.

**Тесты.**
* `max_core/tests/end_turn_movement.rs::a_blocked_route_cell_at_the_turn_end_is_re_routed_not_dropped`
  — обход препятствия в конце хода, остаток маршрута сохранён, скорость потрачена;
* `...::a_blocked_route_cell_of_a_timed_out_close_drops_the_route` — при нулевых
  часах (`end_local_turn_timed_out`) маршрут сбрасывается, как в оракуле;
* `...::the_turn_close_keeps_the_remainder_of_the_route` — маршрут длиннее запаса:
  пройдено ровно на `speed`, остаток (`Some(4)`) сохранён.

**CRC/пины.** Флаг часов живёт вне снапшота; меняется только поведение дренажа для
сценария «недоступная клетка в конце хода». Пины фазы 5 не перепинивались.

### 2. Shift+клик прокладывает маршрут, юнит не двигается

**Оракул.** Курсор при зажатом Shift — **`CURSOR_WAY`** (`WAY_PTR`):
`GameManager_GetUnitActionCursor` (`game_manager.cpp:5989`) для наземных и
`GameManager_GetWindowCursor` (`:4459`) для воздушных; при недоступной клетке или
своём юните под курсором — не `WAY`, а `FRIEND`/`UNIT_NO_GO`. LMB этого курсора
(`:6893-6898`, миникарта `:6693-6697`) отдаёт `ORDER_MOVE` с состоянием
**`ORDER_STATE_MOVE_INIT`** (а не `INIT`). `UnitsManager_InitUnitPath`
(`units_manager.cpp:4787-4801`) в ветке `MOVE_INIT` запрашивает путь, а
`PathRequest::Finish` (`pathrequest.cpp:193-205`) отвечает `RestoreOrders()`:
маршрут остаётся в `unit->path`, приказ возвращается к прежнему — **юнит не идёт**.
Маршрут рисуется для выбранного юнита (`GameManager_RenderScanRangeIndicators`,
`:936-951` → `GroundPath::Draw`, `groundpath.cpp:436-556`): клетки текущего хода
зелёные, следующих ходов — синие. Стартует маршрут по `Done`
(`UnitsManager_PerformAction`, `units_manager.cpp:779-796`).

**Корень.** В порте не было ветки Shift на клик по карте: клик строил обычный приказ
пакета 38 (`IN_PROGRESS`), и юнит сразу шёл. Курсор `WAY` уже был реализован.

**Исправление.**
* `hud::build_route_plot_order` — пакет 08/P3 `ORDER_MOVE`/`MOVE_INIT`;
* `ui::session_map_order_at` — по Shift и доступной (и не занятой своим юнитом)
  клетке отдаёт этот приказ: маршрут прокладывается, юнит стоит, стрелки
  появляются после ответа патфайндера;
* `App::activate_unit_menu_item` (`Done`) — `UnitsManager_PerformAction`: юнит с
  проложенным маршрутом и остатком очков получает `ORDER_MOVE`/`INIT` и идёт.

**Тесты.** `max_app/tests/playtest_fixes.rs::shift_click_plots_the_route_without_moving_the_unit`
(курсор `Way`, состояние `MoveInit`, юнит на месте с теми же очками, маршрут
сохранён и нарисован) и `a_plain_click_still_orders_the_move` (без Shift — обычный
приказ и движение).

### 3. Курсор по умолчанию над UI — синяя рука

**Оракул.** `Cursor_GetDefaultWindowCursor` (`cursor.cpp:63-73`,
`Cursor_DefaultWindowCursorLut`): **все** окна, кроме карты
(`WINDOW_MAIN_MAP`, индекс 38 — `CURSOR_MAP`) и полос прокрутки
(`WINDOW_SCROLL_*` — стрелки), отдают `CURSOR_HAND`.

**Корень.** Порт возвращал `CURSOR_UNIT_NO_GO` над неинтерактивными областями
панели (статистика, журнал, координаты, счётчик хода) — красный запрет там, где в
оригинале рука.

**Исправление.** `cursor::session_cursor`: точка вне карты и вне элементов
управления — `CursorId::Hand`. Запрет оставлен там, где он в оригинале: неактивный
пункт меню команд (`open_window_cursor`) и невозможный приказ на карте
(`window_cursor`).

**Тесты.** `max_app/tests/playtest_fixes.rs::the_cursor_is_a_hand_over_panel_buttons_and_inactive_areas`
и `the_cursor_is_a_hand_over_the_corner_portrait` (перепинены: над `STAT_WINDOW`
ожидается `Hand`).

### 4. Атака своих юнитов при активной команде Attack

**Оракул.** `targeting_mode` свои юниты не фильтрует:
`GameManager_GetWindowCursor` (`game_manager.cpp:4397-4410`) проверяет
`Access_IsValidAttackTarget(selected, team_unit, point)` **без проверки команды** и
отдаёт `CURSOR_ENEMY`; LMB этого курсора (`:6854-6862`) —
`GameManager_SetUnitOrder(ORDER_MOVE_TO_ATTACK, EXECUTING_ORDER, …)`, а
`GameManager_SetUnitOrder` (`:4156-4172`) берёт ветку «цель найдена» только для
чужого юнита, поэтому по своему приказ становится `ORDER_FIRE`/`INIT` по клетке;
сам выстрел находит юнита через `Access_GetTeamUnit(grid, team, SELECTABLE)`
(`UnitInfo::Attack`, `unitinfo.cpp:2711-2743`) — дружественный огонь.
`Access_IsValidAttackTarget` (`access.cpp:1968-1993`) зависит только от **типов**,
не от команды.

**Корень.** Ветка клика по своему юниту игнорировала `targeting_mode` (только
выделяла юнита), а `hud::build_attack_order` отвергает свою цель.

**Исправление.** `ui::session_click_unit`: при `targeting_mode`, выстрелах, цели в
радиусе и валидном типе цели — приказ `ORDER_FIRE` по клетке
(`hud::build_ground_fire_order`, как для пустой клетки в режиме Attack); иначе
клик остаётся выделением (`CURSOR_UNIT_NO_GO` оракула). Курсор уже отдавал
`ENEMY` (проверка только по типу).

**Тест.** `max_app/tests/playtest_fixes.rs::the_attack_command_targets_an_own_unit`:
меню Attack → курсор `Enemy` над своим юнитом → клик даёт `ORDER_FIRE` с
`fire_on` на клетке союзника.

### CRC/пины/golden

* Снапшот и CRC: новых полей нет (флаг часов дренажа вне снапшота), изменение
  поведения — только в дренаже закрытия хода и в UI-приказах игрока; пины фазы 5
  (`phase5_ai_determinism`) не перепинивались.
* Golden QA: курсор не входит в кадр (отдельный SDL-курсор), Shift/атака меняют
  только новые сценарии владельца — прогон всех `.qa` и сверка кадров ниже, в
  `max-brh-qa/plans/golden-triage.md`.

## 2026-12-02 — сгорание стартового депозита при высадке

**Решение владельца.** Стартовый депозит (`start_gold` + кредиты клана) — деньги
**только на закупки перед высадкой** (`CargoMenu`); не потраченный остаток сгорает и
в экономике партии не участвует. После высадки команда начинает с нулевой казной, а
встроенный ИИ покупает апгрейды только на **заработанное** золото (золотой завод,
`unitinfo.cpp:2918-2922`).

**Оракул.**

* `cargomenu.cpp:546-566` (`CargoMenu::BuyUnit`) списывает цену юнита из
  `TeamMissionSupplies::team_gold`; `upgradecontrol.cpp:134-140` — цену апгрейда;
  `cargomenu.cpp:430-459` (`CargoMenu::CommitUpgradeChanges`) сохраняет остаток в
  `TeamMissionSupplies::team_gold` и ведёт `stats_gold_spent_on_upgrades`. То есть
  депозит — отдельный кошелёк фазы мобилизации, а не казна.
* Klei-порт (`max-cpp-port`) на высадке **переносит остаток в казну**:
  `game_manager.cpp:4983` — `UnitsManager_TeamInfo[team].team_units->SetGold(supplies->team_gold)`
  (в `GameManager_ProcessTeamMissionSupplyUnits`, `game_manager.cpp:4967`). Порт
  повторял это буквально (`deploy.rs`: `units.set_gold(team_gold)`), поэтому
  `AiPlayer::BeginTurn` (`aiplayer.cpp:2508-2522`) на ходу 3 тратил депозит на
  апгрейды — трасса `build/llm-smoke/gold-report.md` (−118 gold).
* Канон оригинала (решение владельца) — остаток **сгорает**. Это осознанное
  расхождение с Klei-оракулом: строка `game_manager.cpp:4983` в порт не переносится.

**Исправление.** `max_core/src/deploy.rs::deploy_team_supplies`
(`GameManager_ProcessTeamMissionSupplyUnits`): казна всегда `set_gold(0)`; параметр
`team_gold` из сигнатуры убран, `TeamDeployment::gold` остаётся бухгалтерией
`CargoMenu` и в казну не попадает. Закупки мобилизации не тронуты
(`Mobilization`/`TeamDeployment.supplies/upgrades/gold_spent_on_upgrades`). Закупки
ИИ перед высадкой в порте по-прежнему не реализованы (`deploy.rs`, «Intentional
limitations»): депозит ИИ теперь тоже сгорает, а не просачивается в казну.

**CRC/пины: перепин не потребовался.** Проверено прогоном:

* Сценарии `phase5_ai_determinism` (A.2–A.6) сеют казну напрямую
  (`tests/support/phase5.rs::red_base(..., gold)`) и высадку не используют — все три
  digest'а совпали с таблицей «AI CRC сценариев» (выше).
* `p7` (мини-replay C++ ⇄ Rust), `phase4_save*`, `max_app/tests/app.rs` (SAVE1-пины)
  работают с готовыми состояниями/сейвами, не с высадкой.
* Полный `cargo nextest run --workspace`: 3213 passed, 1 failed (предсуществующий
  `max_assets::asset_inventory`, расхождение 82 418 Б, см.
  `max-brh-docs/architecture/ai-plugin-design.md` §G), 6 skipped — ни один CRC-пин
  не сдвинулся.
* Дайджесты полной партии с высадкой нигде не запинены; LLM-смоук — ручная трасса,
  а не тест. Поэтому таблица CRC не менялась.

**Тесты (по `test-organization.md`).**

* `max_core/src/deploy_tests.rs::deploy_team_builds_base_and_loadout` — казна после
  высадки 0.
* `max_core/tests/phase1_deploy.rs::deployed_base_keeps_both_teams_alive_after_a_turn`
  — 0 сразу после высадки и после раунда (дохода нет).
* `max_app/tests/start_phases.rs::unspent_starting_deposit_burns_at_landing` —
  (a) депозит доступен в `CargoMenu` (`Mobilization::credits == start_gold`) и учтён
  в `TeamDeployment.gold`, (b) после высадки казна 0;
  `mobilization_buys_units_and_spends_credits` — покупки идут из депозита, остаток
  сгорает.
* `max_core/tests/ai_a5.rs::begin_turn_cannot_spend_the_burned_starting_deposit` —
  (c) ИИ, высаженный с депозитом 150, не покупает апгрейд; после начисления
  заработанного золота покупает.
* QA: `cargo-full.qa` → `assert gold=0`; `production.qa` → `assert gold=0`;
  `upgrade.qa` → `assert gold=0` + QA-команда `credits 150` (замена дохода, чтобы
  экран апгрейдов остался проверяемым); `qa_driver::cargo_full_script_passes_through_the_real_input_path`
  — `gold == 0`.

**Golden: пересъёмки нет.** A/B (`git stash`, все 22 сценария `ci.sh`: `qa_run` +
побайтовое сравнение PNG): **182 кадра, 182 идентичных, 0 отличающихся**. Прогон
`qa_golden_check` даёт те же pre-existing baseline-дрейфы, что на HEAD
(`upgrade/upgrade-done` 4499 px / 1.465 %, `production/*` 4408–8494 px,
`cargo/` 0.223–0.895 % — ниже порога); они записаны в
`max-brh-qa/plans/golden-triage.md` и с правкой не связаны.

## 2026-12-03 — стартовые закупки ИИ (RollTeamMissionSupplies) и конструктор у площадки

Два пункта живой проверки владельца. Первый — реализация оракульного поведения,
второй — исправление видимого дефекта.

### 1. Предвысадочные закупки ИИ (`RollTeamMissionSupplies`)

**Оракул.**

* `aiplayer.cpp:1305-1645` (`AiPlayer::RollTeamMissionSupplies`): депозит
  (`settings["start_gold"]` + `Clans::GetCredits(clan)`, `:1314-1318`), затем
  свободный загруз `GetMissionLoadout` (`SC_L0001`) и покупки по стратегии
  (`AddUnitToTeamMissionSupplies`, `:1257-1284`: `Ai_GetNormalRateBuildCost` +
  `cargo / 5`, кламп груза, лимит 20 юнитов), в конце — `ChooseInitialUpgrades`
  (`:2056-2073`): апгрейды по `ChooseStrategicBuildOrders(true)` и
  `ChooseUpgrade`/`UpgradeUnitType` (те же, что в ходовом цикле `:2503-2522`).
* Вызов — `AiPlayer::SelectStrategy` (`aiplayer.cpp:4075`), т.е. из
  `Ai_SetupStrategy` (`game_manager.cpp:3098`) **до** `PopulateMapWithResources`
  (`:3106`) и высадок (`game_manager.cpp:3110`). Депозит — кошелёк фазы
  мобилизации (`cargomenu.cpp:546-566` `BuyUnit`, `upgradecontrol.cpp:134-140`,
  `cargomenu.cpp:430-459` `CommitUpgradeChanges`); остаток сгорает (решение
  владельца 2026-12-02).

**Реализация.**

* Новый модуль `max_core/src/ai/supplies.rs`: `AiMissionSupplies`
  (`units` + `team_gold`), `add_unit_to_team_mission_supplies`,
  `victory_conditions_factor` (`:1286-1303`), `roll_team_mission_supplies` — все
  девять стратегий по строкам оракула, включая ветки `factor`/`not_axis` и
  клампы. `choose_initial_upgrades` (в `ai/research.rs`) больше не `#[cfg(test)]`
  и принимает **кошелёк** и **бюджет вызова** отдельно — как в C++, где параметр
  `team_gold` ограничивает вызов, а списание идёт в
  `TeamMissionSupplies::team_gold` (`aiplayer.cpp:2063-2064`).
* `max_core/src/deploy.rs`: `ai_mission_supplies` роллит загрузки **всех**
  компьютерных слотов до первой высадки (порядок оракула), затем
  `deploy_starting_units_with` высаживает их; человеческие слоты сохраняют
  `TeamDeployment::supplies` (их `CargoMenu`).
* `max_app/src/lib.rs` (`build_world_into`): `Ai_Init` + `Ai_SetupStrategy` для
  компьютерных слотов выполняются ДО высадки (`game_manager.cpp:3088-3104`), со
  своим потоком RNG от seed матча (`Randomizer_SetSeed` → `Ai_SetupStrategy` →
  повторный `SetSeed` в `GameManager_PopulateMapWithResources`,
  `game_manager.cpp:4730`), поэтому закупки не зависят от генерации карты и
  уровня обломков. Настройки партии (`opponent`, `team_strategy`, `victory_*`)
  теперь едут в `NewGameConfig` — иначе они применялись уже после высадки.
  `App::start_local_game` больше не вызывает `ai_init`/`ai_setup_strategy`:
  `Ai_SetupStrategy` идемпотентен (`AiPlayer::strategy_selected`), иначе второй
  вызов перебрасывал бы стратегию над уже высаженными юнитами.
* `max_core/src/ai/strategy.rs`: поле `strategy_selected` (в снапшот/V70 и в
  AI-дайджест не входит).

**Контракт внешних драйверов.** `DriverPhase::Deploy` объявлен, но хост его не
доставляет (`DriverHost::start_turn` — первая фаза); слот с внешним драйвером
высаживается ровно как встроенный. Задокументировано в `deploy.rs`
(«AI pre-deployment purchases») и `max-brh-docs/architecture/ai-plugin-design.md`
§4.1: пре-деплойный хук (тренировочное дерево/LLM) — отдельная задача, до него
поведение всех компьютерных слотов — закупка по оракулу.

**CRC/пины.** `phase5_ai_determinism` (6 сценариев) **не перепинивались** —
сценарии фазы 5 сеют базу напрямую (`support/phase5.rs::red_base`) и высадку не
используют; прогон `nextest -p max_core` — 1063/1063 зелёные. `p7`
(мини-replay C++ ⇄ Rust) не затронут: в replay нет ходов ИИ. Дайджесты полной
партии с высадкой нигде не запинены.

**Тесты (по `test-organization.md`).**

* unit `max_core/src/ai/supplies_tests.rs` — 11 тестов: свободный загруз +
  список стратегии, «депозит не перерасходуется» (9 стратегий, независимый
  леджер `build_cost + cargo/5` + апгрейды), апгрейды из депозита, а не из
  казны, нулевой депозит, `AXIS_INC` без инженеров, `victory factor` 0/1/2,
  лимит 20 юнитов, детерминизм, тариф груза, высадка купленного загруза через
  `deploy_starting_units_with`.
* unit `ai/research_tests.rs::choose_initial_upgrades_spends_mission_gold` —
  кошелёк депозита, казна не трогается.
* интеграционный `max_core/tests/ai_a5.rs::begin_turn_cannot_spend_the_burned_starting_deposit`
  — после высадки казна 0; `stats_gold_spent_on_upgrades` = снимок закупок
  мобилизации и не растёт на ходу без золота.
* интеграционные `max_app/tests/app.rs` (P2-вектор и реальная карта: стартовых
  юнитов больше свободного загруза — закупки ИИ) и
  `max_app/tests/start_phases.rs::default_config_keeps_the_old_behavior`.

### 2. Конструктор отдельно от площадки строительства

**Симптом (живая партия).** При строительстве конструктор оказывался не у
площадки: призрак 2×2 (лента) мог стоять отдельно от строителя, а подтверждение
места — отменяться «invalid cell».

**Оракул.** `MobileBuildMenu::Build` (`buildmenu.cpp:872`) → `UnitsManager_IssueBuildOrder`
(`:921`) ставит `ORDER_BUILD`/`ORDER_STATE_SELECT_SITE` **сразу** при
подтверждении меню, поэтому конструктор замирает, а лента привязана к его клетке
(`GameManager_GetBuilderUnitCursor`, `game_manager.cpp:5829`: якорь 2×2 — один из
четырёх, накрывающих клетку строителя). `GameManager_PathBuild`
(`game_manager.cpp:4566`) ставит `move_to = TempTape->grid`.

**Корень (порт).** Порт намеренно не трогает состояние партии в режиме выбора
места (`buildsite.rs`, «Deliberate differences»), поэтому конструктор
**продолжает идти**, пока игрок выбирает площадку (документная разница с C++).
Призрак рисовался по полю `anchor`, выставленному последним движением мыши, а
подтверждение валидировало тот же устаревший якорь — если конструктор успевал
уйти из этого 2×2 (или камера после закрытия `BuildMenu` уезжала на строителя,
`ba20fb9e`), лента оставалась «позади», а клик отменял заказ.

**Исправление.** `buildsite::BuildSiteSelect::anchor_at` пересчитывает якорь от
**текущей** клетки строителя (кандидат, не накрывающий её, заменяется
накрывающим); через него работают `valid`, `cursor_id`, `status_line`,
`draw_ghost` (render) и `confirm_build_site`. Опорные unit-тесты:
`buildsite_tests.rs::a_walking_builder_keeps_the_ghost_on_its_cell` и
`a_damaged_anchor_is_replaced_on_the_builder`.

**Тесты (регресс).**

* `max_app/tests/build_site_follow.rs` — 2 интеграционных: место, подтверждённое
  на ходу конструктора (3 клетки от открытия режима), ставится **на**
  строителя (`site_covers`), и дальше строитель работает, не выходя из
  габарита площадки. На коде до правки оба падают («the site is placed on the
  confirmation frame» — заказ отменяется), после — зелёные.
* `max_app/tests/build_site.rs::ghost_follows_a_walking_builder` — призрак в
  кадре переезжает на новую клетку строителя.

**Golden.** `production.qa` — PASS; эталоны `golden/production` пересняты
(21 кадр дрейфовал 1.20–2.84 %: призрак на конструкторе + фаза анимации при
более длинном ИИ-ходе). Разбор — `max-brh-qa/plans/golden-triage.md`,
раздел 2026-12-03. Остальные наборы эталонов требуют такого же триажа при
следующем полном прогоне `ci.sh`.

**Обновление 2026-12-03 (по отчёту владельца).** Диагноз выше признан неверным:
порт не ставил `ORDER_BUILD`/`SELECT_SITE` на `Done`, поэтому конструктор
продолжал идти, а пересчёт якоря от **текущей** клетки лишь маскировал это.
Теперь `Done` сразу отдаёт 08/P4 `ORDER_BUILD`/`SELECT_SITE` со сбросом
маршрута (`buildmenu.cpp:915-921`) — строитель замирает; призрак выбирается
мышью из четырёх 2×2, накрывающих его клетку (`game_manager.cpp:5829`);
подтверждение ставит площадку в `move_to = TempTape->grid`
(`game_manager.cpp:4566`), отмена восстанавливает прежний приказ
(`game_manager.cpp:3529`). Опорные тесты: `tests/build_site_oracle.rs`
(замирание, четыре якоря, подтверждение, отказ невалидной клетки),
`buildsite_tests.rs::select_site_order_freezes_the_builder_and_drops_its_route`,
`the_anchor_is_always_one_of_the_four_cells_around_the_builder`; прежний
`tests/build_site_follow.rs` удалён.

### Наблюдение: длина ИИ-хода выросла

С оракульной стартовой армией (150 кредитов → 13–18 юнитов вместо 3) ИИ-ход в
TB длится до `LOCAL_AI_TICK_LIMIT` (12 000 тиков) в матче **без** лимита времени
на ход: `AiPlayer::CheckEndTurn` (`aiplayer.cpp:2828`) держит ход, пока
`tasks_pending` (юниты действуют), — ровно как в оригинале, где ход обрезает
таймер (`GameManager_HandleTurnTimer`, минимум 15 s). Следствия: `soak`
(2 ИИ × 6 ходов) и сценарии QA с ИИ идут заметно дольше; `production.qa` —
35.7 s. Отдельного решения владельца требует, применять ли к порту
C++-кламп `max(endturn, 45)` для компьютерных ходов (сейчас порт берёт
`settings["endturn"]` как есть, и `0` = без окна).

**Измеренное следствие для валидации.** Интеграционный `max_app/tests/soak.rs`
(6 ходов × 2 ИИ × 2 прогона) в этой сессии **не доведён до конца**: раунд стоит
≈24 000 кадров (по 12 000 на ИИ-ход, до предохранителя), прогон — больше часа
процессорного времени; при 3 юнитах тот же тест занимал секунды. Тест не
менялся (свойства те же); нужен либо C++-кламп окна ИИ-хода, либо сокращение
длины теста — решение владельца/QA. Остальные наборы: `nextest -p max_core`
1063/1063, `nextest -p max_app` (без `soak`) 1370 passed / 4 skipped.

## 2026-12-04 — атака стоящего инженера/конструктора и тайминг выстрела в радиусе (замечания владельца 1–2)

Два замечания живой проверки: (1) ИИ не атакует неподвижных инженеров/конструкторов
врага; (2) скауты, имея возможность атаковать, не стреляют, а ждут следующего хода.
Проверены оба слоя — встроенный ИИ (`max_core::ai`) и скриптовое дерево `plugin.bt-tree`.

### 1. Цель — неподвижный инженер/конструктор

**Оракул.**

* `TaskKillUnit::TaskKillUnit` (`taskkillunit.cpp:40-55`): у невооружённой цели
  `required_damage = 1`, `hits` не удваивается; `TaskKillUnit::UpdateDemand`
  (`:511-532`) даёт `wanted = target->hits` и допуск `hits = wanted × 5/4`.
  Класс цели — любой юнит, не только вооружённый.
* `AiAttack_GetTargetValue` (`aiattack.cpp:46-66`) считает ценность по типу
  (`ATTRIB_RANGE`/`ATTRIB_TURNS`/`ATTRIB_SCAN`), оружие цели не требуется;
  `AiAttack_SelectTargetToAttack` (`:554`) и `AiAttack_ProcessAttack` (`:330`) не
  фильтруют по `ATTRIB_ATTACK > 0`.
* Встроенный ИИ ставит `RemindAttack` на каждый свой юнит с `shots > 0` в
  `AiPlayer::BeginTurn` (`aiplayer.cpp:2550`, `:2563`) → `AiAttack_EvaluateAttack`
  (`aiattack.cpp:701`) → `ProcessAttack`; цель — любой замеченный юнит в радиусе
  (или в скане, с подходом). Отдельная ветка `AiAttack_IsWithinReach` +
  `TaskKillUnit` — не единственный путь атаки.

**Проверка порта.**

* builtin: `Reminder::Attack` (`ai/reminders.rs`) → `evaluate_attack` (`ai/attack.rs`)
  → `select_target_to_attack`; фильтров по вооружённости нет. Сценарий «танк/скаут
  стоит в 3 клетках от неподвижного ENGINEER» даёт `ORDER_MOVE_TO_ATTACK` и урон в
  том же ходу ИИ. Поведение **не менялось**, правок builtin нет.
* дерево: `pick_engagement` (`bt/tree.rs`) перебирает `visible_enemies()` и
  `armed_units()` без фильтра по типу цели; `P(t)` (`heuristics::target_priority`)
  только ранжирует (невооружённая цель получает меньший приоритет, но не
  исключается); `CanAdvance`/`AdvanceOnEnemy` не перебивают ветку боя — при
  принятом engagement `pick_advance` возвращает `None`. Фильтра, мешающего цели,
  нет.
* **Отдельное наблюдение (не менялось в этой задаче).** `pick_engagement` требует
  выполнить групповой demand оракула (`projected × 4 ≥ hits × demand_quarters`).
  Для одиночного скаута по неподвижному ENGINEER это 12 × 4 = 48 < 14 × 5 = 70,
  поэтому ветка боя отказывает; при видимом вооружённом враге `FinishOff`
  (`finish_target`: `own < enemy_value × ratio`) тоже не включается, и скаут просто
  стоит рядом. Встроенный ИИ в этом случае стреляет через `RemindAttack`
  (`evaluate_attack` не требует demand). Это не фильтр по типу и не тайминг из п. 2;
  менять правило — отдельное решение владельца/аналитика (снижение demand или
  добавление reminder-семантики в дерево), в правку не включено.

### 2. Тайминг: выстрел в радиусе уходил в следующий ход

**Оракул.** `Access_AreTaskEventsPending` (`access.cpp:2270-2306`) держит закрытие
хода, пока есть `ORDER_FIRE`, `ORDER_EXPLODE`, `ORDER_ACTIVATE`, …, не-`EXECUTING`
движение и списки `UnitsManager_DelayedAttackTargets`. То есть выстрел, заказанный
перед концом хода, обязан исполниться в **своём** ходу.

**Корень (порт).** `GameState::task_events_pending` портировал только движение.
Трасса `plugin.bt-tree` (танк в 3 клетках от ENGINEER): на тике 0 дерево выдаёт
`ORDER_MOVE_TO_ATTACK`/`INIT`, на тике 1 — `EndTurn`; при закрытии хода танк уже в
`MOVE_TO_ATTACK`/`EXECUTING_ORDER`, `pursue_enemy` успевает поставить
`UnitsManager_Units[team]`, но drain (`closing_turn_pending`) не ждёт `Fire` и
заканчивается; `ORDER_FIRE/INIT` остаётся на следующий тик — то есть на ход
следующей команды. Владелец видит «ИИ не стреляет, пока не начнётся следующий ход».

**Исправление.** `max_core/src/game.rs`:

* `task_events_pending` ждёт (`access.cpp:2273-2274`) `Fire`/`Explode` закрывающейся
  команды и `units_active[team]` (запланированная реакция,
  `units_manager.cpp:3526`);
* новый `unit_attack_ready_to_fire` повторяет условие стрельбы
  `UnitsManager_PursueEnemy` (`units_manager.cpp:3516-3568`): `MOVE_TO_ATTACK`/
  `EXECUTING_ORDER`, цель жива/видима/не `IDLE`, есть `shots`+`ammo`,
  `Access_IsWithinAttackRange`; тогда залп из нескольких выстрелов не разрезается
  границей хода;
* `disable_fire` и `delayed_reaction != 0` исключены (иначе ход мог бы не закрыться);
  общий `ORDER_STATE_INIT` оракула **намеренно не портирован** — дерево шлёт
  `Sentry`/`INIT` в `ReleaseStaleAttacks`, и такой ход не закрылся бы никогда.

### 3. Тесты (по `test-organization.md`)

* `max_core/tests/turn_close_attack.rs` — интеграционный: танк и скаут получают
  боевой пакет `MOVE_TO_ATTACK`/`INIT` по неподвижному ENGINEER и сразу закрывают
  ход; проверяется, что `turn_close_pending` держится и урон нанесён до перехода
  к следующей команде. На коде до правки падает
  (`before 14, after Some(14), 2 ticks`).
* `max_drivers/tests/bt_attack_timing.rs` — тот же сценарий через реальный
  `plugin.bt-tree` (`EventDriverHost` + `fair_training_manifest`) и реальное закрытие
  хода; проверяется и сам `ORDER_MOVE_TO_ATTACK` по инженеру, и урон в своём ходу.
  На коде до правки падает.
* `max_core/tests/phase5_ai_combat.rs::a_standing_enemy_engineer_in_range_is_attacked_in_the_ai_turn`
  — встроенный ИИ: замечает стоящего ENGINEER (sentry + visibility), ставит
  `MOVE_TO_ATTACK` и наносит урон в своём ходу.
* `max_app/tests/ai_turn_timer.rs` — сценарий ставит RED-ракетчику `Fire`/`INIT`
  прямо перед `local_end_turn`; теперь закрытие хода сначала доигрывает выстрел
  (`settle_turn_close`), как оракул, и только затем начинается ход ИИ. Без этой
  поправки счётчик тиков ИИ был 0: тест ожидал, что выстрел уйдёт в чужой ход.
* `max_app/tests/turn_based.rs::first_turn_end_turn_with_a_missile_in_flight_returns_to_the_player`
  — игрок жмёт End Turn с ракетой «в полёте»; теперь `local_end_turn` держит фазу
  `Advancing`, пока `Fire`/снаряд не доигран, и только затем начинается ход ИИ.
  Тест доигрывает закрытие (`sample_effects` в цикле drain) и по-прежнему проверяет
  отсутствие зависания и возврат хода игроку.

### 4. CRC/перепин

Правка не меняет цели/приоритеты builtin и не добавляет полей в состояние: меняется
только момент, когда уже выданный приказ исполняется. CRC-сценарии фазы 5
(`phase5_ai_determinism`) и `p7` закрывают ход через `06` + `enter_end_turn`, а не
через `end_local_turn`/drain, поэтому **перепин не потребовался**.

**Прогоны.** `cargo check --workspace` — зелёный. `cargo nextest run --workspace`
(фильтр `not test(short_headless_soak_completes_and_is_deterministic)`) — **3293
passed, 7 skipped, 0 failed**. Долгий `max_app::soak`
(`short_headless_soak_completes_and_is_deterministic`, 6 ходов × 2 ИИ × 2 прогона,
известный по записи 2026-12-03) запускался отдельно и за **63 минуты** процессорного
времени не завершился; падений и ошибок нет. Это не новый дефект и не следствие
правки (длина задана `LOCAL_AI_TICK_LIMIT` на ход ИИ, армия 13–18 юнитов); тест
оставлен на отдельный прогон/решение владельца, как и записано 2026-12-03.

**Наблюдение по тестам, ожидавшим прежний тайминг.** Два интеграционных теста
строили сценарий «игрок жмёт End Turn с недокрученным выстрелом» и ожидали, что
фаза сразу станет `AiTurn`: `max_app/tests/ai_turn_timer.rs` (ракетчик получает
`Fire`/`INIT` перед концом хода) и
`max_app/tests/turn_based.rs::first_turn_end_turn_with_a_missile_in_flight_returns_to_the_player`
(ракета «в полёте»). Теперь они доигрывают закрытие хода (`settle_turn_close` /
цикл `Advancing`), как это делает приложение и оракул, и проверяют прежние
свойства (бюджет выстрелов, отсутствие зависания, возврат хода игроку).

### 5. QA/golden

* `qa_run ai-turn.qa` — PASS (2705 кадров), `qa_run sp-full.qa` — PASS (1276
  кадров, 14 PNG), `qa_run sp-tb.qa` — PASS (2061 кадров, 3 PNG); `qa_run
  combat-tb.qa` падает на шаге 35 **и на HEAD** (до правки `unit-order=MoveToAttack`
  вместо `Fire` после 2 тиков) — предсуществующий дефект сценария, к этой правке не
  относится.
* A/B (правка против HEAD, `git stash`): `ai-turn` 4/4, `sp-full` 14/14 и `sp-tb`
  3/3 кадров побайтно идентичны — визуального изменения нет. `qa_golden_check`
  показывает тот же дрейф, что и HEAD (AI-сценарии снимаются на другом тике;
  `sp-tb-turn1` 2.98 %, `options.png` 2.13 % и т. п.) — пересъёмка эталонов не
  требуется.

## 2026-12-04 (вечер) — площадка ИИ под строителем и граница хода (репро владельца, The Cooler)

Два дефекта из живой партии: RED (human) против `plugin.bt-tree` (GREEN) на
**The Cooler** (world 3 → `SNOW_4.WRL`). Репро — `build/cooler-repro.ps1` (клики
SendInput, кадры PrintWindow, трасса `[team]`/`[site]` из `MAX_DEBUG_INPUT`).

### 1. Площадка ИИ далеко от строителя

**Оракул.** `UnitInfo::StartBuilding` (`unitinfo.cpp:2751-2794`) ставит ленту/конусы в
`move_to` (`DeployConstructionSiteUtilities`, `:3802-3827`), а конструктор только
«въезжает» в ленту (`PositionInTape`, `units_manager.cpp:3187`) — площадка обязана
накрывать клетку строителя. Игрок выбирает такой якорь
(`GameManager_PathBuild`, `game_manager.cpp:4566-4598`), ИИ сначала идёт на площадку
(`TaskCreateBuilding::Execute` → `TaskMove`, `BeginBuilding` → `BuildOrder` при
`grid == site`, `taskcreatebuilding.cpp:735-860`, `:227-236`).

**Корень.** `events::apply_packet_08` принимал `08/P4 ORDER_BUILD` с любым
`move_to` и сразу ставил ленту; дерево выбирало площадку по карте (лучший
Chebyshev-угол у руды/базы), не глядя на строителя. Для CONSTRCT `PositionInTape`
работает только внутри ленты, поэтому строитель навсегда застревал в
`ORDER_AWAIT_TAPE_POSITIONING`.

**Репро.** `build/cooler-repro-before` (HEAD): `builder 8204@(75,68) tape (76,71)
distance 3` на ходах 2–6, строитель не двигается. `build/cooler-repro-after`:
(75,68) → (74,70) → (76,71), на ходу 6 `distance 0` — стоит **на** ленте
(`13-turn6-green-site.png`).

**Исправление.** `production::site_covers_builder` + отказ в
`events::apply_packet_08` (мобильный строитель принимает `ORDER_BUILD` только на
якорь, накрывающий его клетку; юнит сохраняет прежний приказ, детерминированно на
всех пирах). Драйвер `bt-tree`: если строитель не на якоре — `ORDER_MOVE` на
площадку, `BuildOrder` только по прибытии; цель запоминается в блэкборде
(`AiBlackboard::construction_site`), иначе счёт (дистанция до hub, а hub — центроид
своих юнитов) «водит» строителя между двумя соседними углами; если строитель уже
стоит на годной клетке (здание у базы, шахта на руде) — площадка ставится сразу.

### 2. «GREEN раньше RED»: граница хода

Живое репро на обоих билдах показывает, что **раунд открывает RED (slot 0)**:
`GameManager_TeamTurnTurnBased` стартует с `PLAYER_TEAM_RED`
(`game_manager.cpp:451-458`), `turn_counter` 1→7, GREEN не двигается в ходу RED.
Настоящий дефект того же класса — суженный предикат дренажа закрытия хода:
`task_events_pending` смотрел только закрывающуюся команду и только
movement/fire, теряя оракульные клаузы `AWAIT_TAPE_POSITIONING`/`AWAIT_SCALING`/
`ACTIVATE`/`AWAIT_DISABLE|STEAL`/`DESTROY` и чужие команды
(`Access_AreTaskEventsPending`, `access.cpp:2270-2315` обходит все пять списков
всех команд). Из-за этого чужие задачи (подготовка площадки, рост здания,
маршруты) продолжали исполняться в ходу человека — в репро «до» на каждом ходу RED
у GREEN живой приказ `ORDER_BUILD`/`AWAIT_TAPE_POSITIONING`.

**Исправление.** Предикат — оракульный глобальный; сохранены портовые дополнения:
«выстрелит на следующем проходе» (только закрывающаяся команда, `1a17d71d`),
маршрут строителя закрывающейся команды (`UnitInfo::route_pending`) и
`UnitsManager_Units[team]`. Generic-клауза `ORDER_STATE_INIT` намеренно не
включена (дерево шлёт `Sentry`/`INIT`; оракульная клауза повесила бы ход —
комментарий в `game.rs`).

### 3. Тесты

* `max_core/tests/build_site_guard.rs` (новый): далёкая площадка отклоняется (нет
  заказа/ленты, детерминизм), якорь под строителем принимается, 1×1-инженер — только
  своя клетка.
* `max_core/tests/turn_order.rs` (новый): первый и каждый следующий раунд открывает
  slot 0; чужой конструктор в `AWAIT_TAPE_POSITIONING` держит границу хода.
* `max_app/tests/turn_based.rs::the_human_slot_zero_opens_every_round` — путь живого
  старта партии.
* `max_drivers/tests/bt_training.rs` — шахта/завод: сначала `Move`, затем `Build` на
  якоре (`walk_to_the_site_and_build`); туррели Defensive снова строятся;
  `cycle5_report` — «не хуже» (10/10 → 10/10).
* `max_core/src/game_tests.rs::the_turn_close_predicate_covers_pending_move_orders` —
  чужая команда держит границу хода.

### 4. QA/golden

`sp-tb`, `move-input`, `build-site-anchor`, `production`, `sp-full` — PASS;
`save-load` — PASS (`units=20` → 29/30: площадки ИИ под строителем, save/load без
потерь); `ai-turn` — PASS (`tick 400` вместо 1: в Simultaneous Moves закрытие хода
ждёт параллельного разведчика ИИ). `production` golden 30/30 = 0 px; остальные
дрейфы — ровно те же предсуществующие числа (раздел «атака в радиусе», 2026-12-04):
разница только в строках статуса/лога. Пересъёмки нет. Подробно —
`max-brh-qa/plans/golden-triage.md`, раздел «2026-12-04 (вечер)».

## 2026-12-04 (вечер, 2) — TB: заморозка чужих команд, порядок слотов, полный залп

Три дефекта владельца из живой Turn Based партии: (1) юнит неактивной команды
двигался в чужой ход; (2) порядок ходов `RED → GREEN → BLUE → GRAY`; (3) атака
стреляла один раз вместо всех доступных выстрелов.

### 1. Чужая команда не исполняет приказы в чужой ход

**Оракул.** `GameManager_TeamTurnTurnBased` (`game_manager.cpp:451-498`): ход
команды — это её собственные приказы; граница хода — `while
(Access_AreTaskEventsPending()) GameManager_ProgressTurn();` (`:488-490`). Хотя
предикат (`access.cpp:2270-2315`) обходит списки всех команд, Turn Based
инвариант — приказы команды принадлежат **её** ходу: они выданы и исполнены,
пока её ход активен, и доигрываются дренажом закрытия **её** хода. Прежнее
чтение предиката как «глобального» (`68427f6e`) оставляло чужие задачи (маршрут,
стройку) в дренаже закрывающейся команды, и обычный проход приказов исполнял их
в чужом ходу — живой дефект «зелёный идёт в ходу RED».

**Корень.** `task_events_pending` читал задачи всех команд, а `process_orders`
обрабатывал все юниты в любом фазе (`GameState::order_pass_frozen`
отсутствовал).

**Исправление** (`max_core/src/game.rs`):

* `task_events_pending(team)` — только юниты **закрывающейся** команды (плюс её
  `delayed_attack_targets[team]` и `units_active[team]`);
* `order_pass_team` + `order_pass_frozen`: в Turn Based проход приказов
  исполняет только действующую команду — закрывающуюся во время дренажа, иначе
  `active_turn_team`. Чужие юниты пропускаются в `process_unit_orders` и не
  получают бюджет движения (`grant_movement_budget`);
* исключения — движковые боевые состояния: `ORDER_FIRE` (реакция,
  `UnitsManager_CheckReaction`/`CheckDelayedReactions`, `units_manager.cpp:4709`,
  `:4888`) и `ORDER_EXPLODE`/`ORDER_STATE_DESTROY` (взрыв смерти). Иначе часовой не
  ответил бы на движение, а анимация смерти замерла бы до хода своей команды;
* `SimultaneousMoves`/real-time — без фильтра: там действуют все команды
  (`GameManager_ProcessTick` обрабатывает все списки).

**Тесты.** `max_core/tests/turn_order.rs`:
`a_foreign_move_order_is_frozen_during_the_active_turn` (чужой `ORDER_MOVE` не
двигает юнита в ходу RED и не держит закрытие; в свой ход — движет),
`a_foreign_site_being_prepared_neither_holds_nor_runs_in_the_foreign_turn`
(чужой `AWAIT_TAPE_POSITIONING` не держит границу и не работает в чужом ходу).
`game_tests::the_turn_close_predicate_covers_pending_move_orders` обновлён: чужая
задача границу не держит.

### 2. Порядок ходов RED → GREEN → BLUE → GRAY

**Оракул.** `GameManager_TeamTurnTurnBased` (`game_manager.cpp:458-459`):
`for (team = PLAYER_TEAM_RED; team < PLAYER_TEAM_MAX - 1; ++team)` — слоты 0..3 по
возрастанию; `begin_round` сбрасывает курсор на 0 (`:458`), поэтому каждый раунд
открывает RED.

**Результат.** Машина хода (`begin_round`/`upcoming_team`/`next_team`,
`start_team`: `round_team = slot + 1`) корректна; подтверждено и закреплено, без
изменения кода:

* `max_core/tests/turn_order.rs::the_round_visits_the_slots_in_oracle_order_for_twelve_turns`
  — 12 ходов: `0,1,2,3,0,1,2,3,0,1,2,3` (3 раунда);
* `max_app/tests/turn_based.rs::the_live_loop_visits_every_slot_in_oracle_order_for_eight_rounds`
  — 32 командных хода через живой локальный цикл (`local_update`/`local_end_turn`,
  реальные ходы компьютеров и дренаж) — та же последовательность.

### 3. Атака расстреливает все доступные выстрелы

**Оракул.** `UnitsManager_PursueEnemy` (`units_manager.cpp:3516-3603`): валидная
цель вне радиуса, чей подход в этом проходе не выполняется (цель движется и ещё не
встала), — приказ **сохраняется** и повторяется на следующем проходе
(`result = false`); приказ сбрасывается только когда цель пропала/невалидна
(`SetEnemy(nullptr)` + `AWAIT`/`CLEAR_PATH`, `:3582-3593`). Каждый запланированный
выстрел `UnitsManager_CheckDelayedReactions` (`:4888-4921`) превращает в
`ORDER_FIRE`, а `UnitInfo::PrepareFire` (`unitinfo.cpp:4805-4813`) списывает один
`shots` и один `ammo` — так залп `ATTRIB_ROUNDS` выстрелов идёт в одном ходу.

**Корень.** `unit_order::pursue_enemy` слил две ветки оракула: вне радиуса или без
выстрелов он ставил `AWAIT`/`CLEAR_PATH` и **терял приказ**. Атака по движущейся
цели обрывалась после первого выстрела, а в AI-сценарии `LONG` бой вообще не
начинался (0 урона за 30 прогонов, `Approach orders` без `Attack orders`).

**Исправление** (`max_core/src/unit_order.rs`):

* `pursue_enemy` — 1:1 с оракулом: приказ сохраняется, пока цель валидна, и
  сбрасывается только в ветке исчезнувшей/невалидной цели (`!can_pursue` →
  `ScheduleDelayedTasks(true)` → `SetEnemy(nullptr)` → `AWAIT`/`CLEAR_PATH`);
* `Access_RenewAttackOrders` (`access.cpp:1174-1193`, вызывается из
  `GameManager_RefreshOrders`, `game_manager.cpp:865-866`) портирован в
  `GameState::refresh_orders` → `renew_attack_orders`: остановленный приказ
  (`HasMoveOrder`, `EXECUTING_ORDER`, `speed > 0`, `engine == 2`) переводится в
  `ORDER_STATE_INIT`, и дренаж закрытия доигрывает подход и остаток залпа в
  **своём** ходу (группа — `Access_GroupAttackOrder(leader, false)`).

**Попутные дефекты, найденные дренажом (живой риск зависания хода).**

1. Завершённое здание, у которого `prior` = `IDLE`/`BUILDING_READY` (двойной
   `SpawnNewUnit`), после «роста» возвращалось в `BuildingReady` и снова в
   `AWAIT_SCALING/EXPAND` — бесконечный цикл, а
   `Access_AreTaskEventsPending` считает `ORDER_AWAIT_SCALING`, поэтому закрытие
   хода не завершалось. Исправлено: `building_ready` не перезапускает рост уже
   растущего здания и даёт вырожденному зданию `AWAIT`;
   `process_order_await_scaling` не восстанавливает `AWAIT_SCALING` сам в себя
   (юнит-тесты
   `unit_order::tests::a_completed_building_with_a_degenerate_prior_stops_growing`,
   `a_finished_scaling_animation_never_restores_itself`).
2. Приказ движения в `NEW_ORDER`, у которого запрос пути потерян (его снял более
   новый приказ) или путь уже стоит, а группа ещё не собрана, ждал вечно:
   `Access_AreTaskEventsPending` (`access.cpp:2281-2300`) в этом состоянии
   повторно запрашивает путь / вызывает `Access_ProcessNewGroupOrder`. Порт этого
   не делал — закрытие хода не завершалось. Исправлено в `process_order_move`
   (состояние `NEW_ORDER`): `request_path` и `process_new_group_order`;
   интеграционные тесты
   `end_turn_movement::a_new_order_route_at_the_turn_end_requests_its_path_and_walks`,
   `a_new_order_route_with_a_stale_path_at_the_turn_end_settles` и
   `unit_order::tests::a_new_order_move_without_a_request_asks_for_the_path_again`.

**Тесты.** `max_core/tests/turn_based_combat.rs`:
`a_combat_unit_fires_all_of_its_rounds_at_the_target_in_one_turn` (залп
`ATTRIB_ROUNDS` в закрытии, `INIT` и `EXECUTING_ORDER`),
`a_combat_unit_fires_all_of_its_rounds_in_the_active_turn` (в активном ходу),
`a_turn_based_sentry_fires_all_of_its_rounds_at_a_moving_target` (реакция часового
в TB); `max_app/tests/turn_based.rs::a_player_attack_volley_spends_every_round_in_one_turn`
(клик игрока через `hud::build_attack_order`). AI-сценарии: `LONG` снова даёт бой
(`bt_training::cycle3_scenario_matrix`), `ai_build_chain` — стройка идёт.

### 4. Перепины CRC и калибровки

Поведение TB поменялось (заморозка чужих команд и полный залп), поэтому:

* AI CRC (`phase5_ai_determinism`) — перепин всех шести сценариев (таблица
  «AI CRC сценариев» выше): другой проход приказов и другой исход боя в
  фиксированных раундах. `production` изменил только `state_digest`
  (`0xE925 → 0xDE5E`): юниты и выстрелы те же, снапшот несёт состояние задач;
* `max_drivers/tests/bt_training.rs` — харнесс по-прежнему закрывает ход через
  `06` + `END_TURN` (без машинного дренажа), но перед закрытием доигрывает
  оставшееся окно хода: приказы последнего опроса (подход/атака) обязаны
  разрешиться в своём ходу, как в оракульном
  `while (Access_AreTaskEventsPending())`. Без этого залп уходил в следующий ход,
  а с заморозкой чужих команд не исполнялся вовсе (CLOSE/LONG без боя);
* `max_drivers/tests/ai_vs_ai.rs` — gate 1 играет «прочный» мир (`hits = 250`):
  после корректного пошагового боя четыре танка гибли внутри 20-кадрового
  бюджета и матч заканчивался раньше кадра-лимита (гейт сравнивает
  покадровую трассу);
* `max_core/tests/ai_build_chain.rs` — 20/24 раунда → 40: строитель чужой команды
  больше не получает «бесплатных» тиков в чужих ходах, темп стройки на раунд
  упал примерно вдвое;
* `max_app/tests/sabotage_notice.rs` — тик диверсии играется как ход GREEN
  (чужая команда заморожена до своего хода);
* `game_tests::the_turn_close_predicate_covers_pending_move_orders` — ожидание
  «чужая задача держит границу» заменено на обратное (owner decision).

### 5. QA/golden

Запуски `sp-tb`, `ai-turn`, `combat-tb` — см. `golden-triage.md`, раздел
«2026-12-04 (вечер, 2)» (пересъёмка/дрейф по каждому кадру).

## 2026-12-04 (вечер, 3) — скорость за выстрел, побережье, сплэш

Механики по ТЗ `analysis/mechanics-coast-shot-splash.md`.

**1. Скорость за выстрел (новое поведение).** Портирован `UnitInfo::UpdateInfoDisplay`
(`unitinfo.cpp:4195-4211`) в `combat::update_info_display`; вызывается из
`combat::prepare_fire` в пошаговой ветке после `--shots` для юнитов без
`ATTRIB_MOVE_AND_FIRE` (`unitinfo.cpp:4815-4817`). В реальном времени скорость не
списывается (`:4807-4810`); `group_speed` не меняется. Формула —
`speed -= floor((shots+1)·S/R) − floor(shots·S/R)`, насыщение в 0; после каждого
выстрела `speed == floor(shots·S/R)`. Гейт — **только** настройка
`GameManager_RealTime`, а не `play_mode`: в `Simultaneous Moves` с выключенным
реальным временем выстрел тоже списывает скорость (порт 1:1). Тесты:
unit `combat::tests::a_shot_spends_a_share_of_speed_outside_move_and_fire`
(TANK 6→3→0, ARTILLRY 12→6→0, MISSLLCH 6→0, ROCKTLCH 6→3→0, ALNTANK 8→5→2→0;
`SCOUT`/`COMMANDO`/`FIGHTER`/`BOMBER`/`ALNPLANE` без списания при `shots−1`;
real-time без списания; `Simultaneous Moves` + `real_time = false` списывает;
насыщение в 0, `group_speed`); интеграционный
`turn_based_combat::a_turn_based_volley_spends_the_whole_speed_budget`; инвариант
C8 в `development/simulation-invariants.md`.

**2. Побережье — код не менялся.** Сквозные регресс-тесты (симптом «танки ездят по
побережью» не воспроизводится, см. §1.5 ТЗ): `max_core/tests/coast_movement.rs`
(танк обходит полосу побережья и не входит в неё; `ORDER_MOVE` на клетку побережья
у танка блокируется, у амфибии исполняется; `COMMANDO` входит, `CORVETTE`/танк —
нет; клетка побережья стоит 1 очко движения) и
`max_app/tests/move_input.rs::a_tank_cannot_be_clicked_onto_coast_but_an_amphibian_can`
(реальная карта `SNOW_1.WRL`, клик мышью: танку — no-go, амфибии — приказ и вход).

**3. Сплэш — код не менялся.** Регресс-тесты: `phase2_combat.rs::a_heavy_rocket_launcher_hits_exactly_one_target`
(`MISSLLCH` радиус 0 повреждает ровно одну цель; `ROCKTLCH` радиус 2 — данные
`SC_ATTRI` закреплены) и расширенный `area_attack_scales_damage_with_distance`
(цель в трёх клетках от эпицентра не задета).

### Перепины

* AI CRC (`phase5_ai_determinism`) — **перепин не потребовался**: все шесть
  сценариев дали прежние значения таблицы «AI CRC сценариев» (`strategy`
  `0x782A/0x7E20/0xCFAC`, `production` `0x7682/0x0404/0xDE5E`, `factory`
  `0x0A68/0xC68B/0xF037`, `combat` `0x9970/0xF074/0xA3DE`, `research`
  `0x3936/0xE7DE/0x718D`, `recon` `0xC4CB/0xBC19/0x0784`). Списанная выстрелом
  скорость восстанавливается в начале хода команды (`game.rs:3542`,
  `UnitInfo::UpdateProduction`), а снапшоты сценариев снимаются на границе
  раунда — в срез дайджеста разница не попадает (проверено прогоном, значения
  совпали).
* P7 (`max_core/tests/p7.rs`) — **перепин не потребовался**:
  `mini_replay_matches_cpp_digest_bit_for_bit` совпал с C++-вектором
  (`tools/sim_vectors/vectors.txt`), `network_crc_matches_cpp_vector_bytes` —
  packet 45 CRC; закреплённые `phase4_crc` дайджесты `SAVE1.CAM`/`SAVE2.CAM`
  (`0x408A`/`0x20EB`, replay `0x5561`/`0x4BC7`, state `0x1381`/`0xF9A6`)
  не изменились. Причина: P7-вектор — 10 тиков без выстрела, поля `speed/shots`
  в нём не меняются; раскладка `replay_digest`/`state_checksum` не менялась.
* `max_core`: 1089/1089 тестов зелёные, включая `phase5_ai_determinism`,
  `p7`, `phase4_crc` и `crc`/`save`; полный CI-fast nextest — см. отчёт
  Разработчика (soak — отдельный долгий прогон).
* Golden `combat-tb` (10 кадров) и `missile-line` (3) **пересняты**
  (`qa_golden_check --update`), после перепина — 0 px. Изолированный вклад
  механики (A/B: та же ветка с отключённым `update_info_display`) — 177 px
  (0.058 %) на кадрах `missile-line-*` и `combat-tb-explosion*/trail/impact/
  rocket` (строка `Speed` 6→0 у `MISSLLCH`), 103 px (0.034 %) на
  `combat-tb-tank-fired/-restored` (6→3 у `TANK`); `combat-tb-fired/-units` —
  0 px. Остальной дрейф старых эталонов (1.513–1.741 %, танковые кадры
  38.0–38.2 %, `missile-line` 2.864–3.279 %) — предсуществующее устаревание
  сценария и UI (`pursue_enemy` 1:1 отбрасывает `ORDER_IDLE`-цель, `click enemy`
  брал не тот танк, старые имена/статусы), подробности и таблица —
  `golden-triage.md`, «2026-12-04 (вечер, 4)».
* `ai-turn` 1.362–1.385 % и `sp-tb-turn1` 2.979 % / `turn2`/`turn4` 0.991 % —
  **ровно предсуществующий baseline** из `golden-triage.md` («2026-12-04
  (вечер, 2)»), новых дрейфов нет (эталоны не переснимались).
* QA-слой (не оракул): `spawn [at] … enemy …` ставит юниту `AWAIT` (цель
  валидна для `UnitsManager_PursueEnemy`, но не реагирует и не берёт задачи ИИ);
  `click enemy` выбирает ближайшего к выделенному юнита заданного типа (раньше —
  последнего в списке, из-за чего приказ уходил на чужой танк). `combat-tb.qa`
  после залпа ждёт `MOVE_TO_ATTACK` (при `shots == 0` приказ сохраняется,
  `units_manager.cpp:3516-3603`) и в блоке хода ИИ проверяет только закрытие
  (`endturn-frames < 2000`) и итоговый `GameOver`: армия ИИ (owner decision
  2026-12-03) уничтожает три юнита сценария. Кадр `combat-tb-after-ai` снят с
  набора и удалён — он не боевой и невоспроизводим после смены состава армии.
