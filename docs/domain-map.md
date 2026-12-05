# Domain Map — the domain language ↔ oracles correspondence

The canonical correspondence table "domain term → Rust name → C++ identifier
→ source → note". The single domain language (DSL) for analysts, designers,
programmers and architects. Sources: the Interplay Oracle (the original, the
priority of truth) and the Klei Oracle (the C++ port, names/structures).
Extended whenever a new entity is introduced (rule 6 in
[`development/rust-programming-rules.md`](development/rust-programming-rules.md)).

Row format:

| Domain term | Rust name | C++ identifier | Source (file:line) | Note |
|---|---|---|---|---|

## Units

Canonical DSL names (source — the M.A.X. manual + the oracles
(Interplay/Klei) + owner decisions). The "Note" column — where the current
`UnitType` Rust name requires a rename.

| Domain term | Rust name | C++ | Note |
|---|---|---|---|
| Gold Refinery | `GoldRefinery` | `COMMTWR` | rename `CommTower` |
| Power Station | `PowerStation` | `POWERSTN` | — |
| Power Generator | `PowerGenerator` | `POWGEN` | — |
| Barracks | `Barracks` | `BARRACKS` | — |
| Monopole Mine | `MonopoleMine` | `SHIELDGN` | rename `ShieldGenerator`; an Interplay leftover (alien derelict); the token/asset `SHLDGEN.FLC` is a relic of "Shield GeNerator" |
| Radar | `Radar` | `RADAR` | — |
| Material Storage | `MaterialStorage` | `ADUMP` | rename `ADump` |
| Fuel Storage | `FuelStorage` | `FDUMP` | rename `FDump` |
| Gold Vault | `GoldVault` | `GOLDSM` | rename `GoldSmelter` |
| Depot (repair/upgrade) | `Depot` | `DEPOT` | — |
| Hangar | `Hangar` | `HANGAR` | — |
| Dock | `Dock` | `DOCK` | — |
| Connector | `Connector` | `CNCT_4W` | — |
| Road | `Road` | `ROAD` | — |
| Landing Pad | `LandingPad` | `LANDPAD` | — |
| Shipyard | `Shipyard` | `SHIPYARD` | — |
| Light Vehicle Plant | `LightVehiclePlant` | `LIGHTPLT` | — |
| Heavy Vehicle Plant | `HeavyVehiclePlant` | `LANDPLT` | — |
| Support Plant | `SupportPlant` | `SUPRTPLT` | an Interplay leftover (alien derelict); there is no canonical name, a hint of Life Support (`I_LIFESP`) |
| Air Units Plant | `AirUnitsPlant` | `AIRPLT` | — |
| Habitat | `Habitat` | `HABITAT` | — |
| Research Centre | `ResearchCentre` | `RESEARCH` | rename `ResearchCenter` |
| Eco-Sphere | `EcoSphere` | `GREENHSE` | rename `Greenhouse` |
| Recreation Center | `RecreationCenter` | `RECCENTR` | an Interplay leftover (alien derelict) |
| Training Hall | `TrainingHall` | `TRAINHAL` | — |
| Water Platform | `WaterPlatform` | `WTRPLTFM` | — |
| Gun Turret | `GunTurret` | `GUNTURRT` | — |
| Anti-Air | `AntiAir` | `ANTIAIR` | — |
| Artillery | `Artillery` | `ARTYTRRT` | rename `ArtilleryTurret` |
| Missile Launcher | `MissileLauncher` | `ANTIMSSL` | rename `AntiMissile` |
| Concrete Block | `Block` | `BLOCK` | — |
| Bridge | `Bridge` | `BRIDGE` | — |
| Mining Station | `MiningStation` | `MININGST` | — |
| Land Mine | `LandMine` | `LANDMINE` | — |
| Sea Mine | `SeaMine` | `SEAMINE` | — |
| Constructor | `Constructor` | `CONSTRCT` | — |
| Scout (amphibious) | `Scout` | `SCOUT` | `MOBILE_SEA_UNIT\|MOBILE_LAND_UNIT` |
| Tank | `Tank` | `TANK` | — |
| Assault Gun | `AssaultGun` | `ARTILLRY` | — |
| Rocket Launcher | `RocketLauncher` | `ROCKTLCH` | — |
| Missile Crawler | `MissileCrawler` | `MISSLLCH` | — |
| Mobile Anti-Air | `MobileAntiAir` | `SP_FLAK` | — |
| Mine Layer | `MineLayer` | `MINELAYR` | — |
| Surveyor | `Surveyor` | `SURVEYOR` | — |
| Scanner | `Scanner` | `SCANNER` | — |
| Supply Truck | `SupplyTruck` | `SPLYTRCK` | — |
| Gold Truck | `GoldTruck` | `GOLDTRCK` | — |
| Engineer | `Engineer` | `ENGINEER` | — |
| Bulldozer | `Bulldozer` | `BULLDOZR` | — |
| Repair Unit | `RepairUnit` | `REPAIR` | — |
| Fuel Truck | `FuelTruck` | `FUELTRCK` | — |
| Armoured Personnel Carrier | `ArmouredPersonnelCarrier` | `CLNTRANS` | rename `PersonnelCarrier` |
| Infiltrator | `Infiltrator` | `COMMANDO` | rename `Commando` |
| Infantry | `Infantry` | `INFANTRY` | — |
| Escort | `Escort` | `FASTBOAT` | rename `FastBoat` |
| Corvette | `Corvette` | `CORVETTE` | — |
| Gunboat | `Gunboat` | `BATTLSHP` | rename `Battleship` |
| Submarine | `Submarine` | `SUBMARNE` | — |
| Sea Transport | `SeaTransport` | `SEATRANS` | — |
| Missile Cruiser | `MissileCruiser` | `MSSLBOAT` | rename `MissileBoat` |
| Sea Mine Layer | `SeaMineLayer` | `SEAMNLYR` | — |
| Cargo Ship | `CargoShip` | `CARGOSHP` | — |
| Fighter | `Fighter` | `FIGHTER` | — |
| Bomber | `Bomber` | `BOMBER` | — |
| Air Transport | `AirTransport` | `AIRTRANS` | — |
| AWAC | `Awac` | `AWAC` | — |
| Juggernaut (alien) | `Juggernaut` | `JUGGRNT` | — |
| Alien Tank | `AlienTank` | `ALNTANK` | — |
| Alien Assault Gun | `AlienAssaultGun` | `ALNASGUN` | — |
| Alien Plane | `AlienPlane` | `ALNPLANE` | — |

Non-units (effects/decorations) — the Rust names stay; a separate table in
`object-classifier.md`.

## Unit instances and combat groups

Unit-instance names and the group-select/move mechanics — agreed with the
owner; sources:
[`analysis/unit-name-group-select.md`](analysis/unit-name-group-select.md)
(Klei Oracle + Interplay Oracle).

| Domain term | Rust name | C++ identifier | Source | Note |
|---|---|---|---|---|
| Instance ordinal ("Scout 7") | `UnitInfo::unit_id` | `UnitInfo::unit_id` | unitinfo.hpp:414 / architecture/client/state-model.md:587 | u8; the unit's number within the team, issued from `team_unit_counters` on production; part of the unit name; **not to be confused** with `UnitInfo::id` — the global hash-id (unitinfo.hpp:475) |
| Instance production counter (per team and type) | `team_unit_counters` | `CTInfo::unit_counters[UNIT_END]` | ctinfo.hpp:103,49-51 / saveload.cpp:839,852-856 | starts at 1, cycles over 256 (V70 — a u8 array); incremented when a unit is produced (units_manager.cpp:2377-2379); in Rust currently `TeamInfo::unit_counters` (team.rs:74) — rename |
| Combat group | `UnitGroup` | `UnitInfo::unit_list` + `UnitInfoGroup` | unitinfo.hpp:476 / unitinfogroup.hpp:42 / access.cpp:2177-2253 | the leader is the head of the list; rubber-band/Shift+click, limit 10, orders go to the leader only; in Rust currently the parallel tables `GameState::unit_group`/`groups` (game.rs:492-496) |
| Group move budget | `group_speed` | `UnitInfo::group_speed` | access.cpp:1195-1216 | `min(speed)+1` — the combat group's shared move budget; spent by the members while moving, never below 1; a runtime field, not in the V70 save (architecture/client/state-model.md:642) |

## Orders

| Domain term | Rust name | C++ identifier | Source | Note |
|---|---|---|---|---|
| Await | `UnitOrder::Await` | `ORDER_AWAIT` | C++ | 0x00; the default state |
| Transform | `UnitOrder::Transform` | `ORDER_TRANSFORM` | C++ | 0x01; a form/scale change (mine deployment) |
| Move | `UnitOrder::Move` | `ORDER_MOVE` | C++ | 0x02 |
| Fire | `UnitOrder::Fire` | `ORDER_FIRE` | C++ | 0x03 |
| Build | `UnitOrder::Build` | `ORDER_BUILD` | C++ | 0x04; constructor/engineer/plant |
| Activate | `UnitOrder::Activate` | `ORDER_ACTIVATE` | C++/manual | 0x05; retrieve from a depot/hangar/dock, switch a building on |
| Mining re-allocation | `UnitOrder::NewAllocate` | `ORDER_NEW_ALLOCATE` | C++/manual | 0x06; mine allocation (the "Allocate" button) |
| Power On | `UnitOrder::PowerOn` | `ORDER_POWER_ON` | C++ | 0x07 |
| Power Off | `UnitOrder::PowerOff` | `ORDER_POWER_OFF` | C++ | 0x08 |
| Explode | `UnitOrder::Explode` | `ORDER_EXPLODE` | C++ | 0x09 |
| Unload | `UnitOrder::Unload` | `ORDER_UNLOAD` | C++ | 0x0A |
| Clear | `UnitOrder::Clear` | `ORDER_CLEAR` | C++ | 0x0B; bulldozer |
| Sentry | `UnitOrder::Sentry` | `ORDER_SENTRY` | C++ | 0x0C |
| Land | `UnitOrder::Land` | `ORDER_LAND` | C++ | 0x0D |
| Take Off | `UnitOrder::TakeOff` | `ORDER_TAKE_OFF` | C++ | 0x0E |
| Load | `UnitOrder::Load` | `ORDER_LOAD` | C++ | 0x0F |
| Idle | `UnitOrder::Idle` | `ORDER_IDLE` | C++ | 0x10; disabled |
| Repair | `UnitOrder::Repair` | `ORDER_REPAIR` | C++ | 0x11 |
| Refuel | `UnitOrder::Refuel` | `ORDER_17` | C++/V70 | 0x12; **not implemented in the C++ port** (V70 `ORDER_TYPE_REFUEL`); reserved for a future extension |
| Reload | `UnitOrder::Reload` | `ORDER_RELOAD` | C++ | 0x13 |
| Transfer | `UnitOrder::Transfer` | `ORDER_TRANSFER` | C++/manual | 0x14; the "Transfer" button |
| Halt Building | `UnitOrder::HaltBuilding` | `ORDER_HALT_BUILDING` | C++ | 0x15 |
| Await Scaling | `UnitOrder::AwaitScaling` | `ORDER_AWAIT_SCALING` | C++ | 0x16 |
| Await Tape Positioning | `UnitOrder::AwaitTapePositioning` | `ORDER_AWAIT_TAPE_POSITIONING` | C++ | 0x17 |
| Await Steal Unit | `UnitOrder::AwaitStealUnit` | `ORDER_AWAIT_STEAL_UNIT` | C++ | 0x18; infiltrator |
| Await Disable Unit | `UnitOrder::AwaitDisableUnit` | `ORDER_AWAIT_DISABLE_UNIT` | C++ | 0x19; infiltrator |
| Disable | `UnitOrder::Disable` | `ORDER_DISABLE` | C++ | 0x1A |
| Move To Unit | `UnitOrder::MoveToUnit` | `ORDER_MOVE_TO_UNIT` | C++ | 0x1B |
| Upgrade | `UnitOrder::Upgrade` | `ORDER_UPGRADE` | C++ | 0x1C |
| Lay Mine | `UnitOrder::LayMine` | `ORDER_LAY_MINE` | C++ | 0x1D |
| Move To Attack | `UnitOrder::MoveToAttack` | `ORDER_MOVE_TO_ATTACK` | C++ | 0x1E |
| Halt Building (2) | `UnitOrder::HaltBuilding2` | `ORDER_HALT_BUILDING_2` | C++ | 0x1F; auto-resume when resources arrive |

## States

| Domain term | Rust name | C++ identifier | Source | Note |
|---|---|---|---|---|
| Init | `UnitOrderState::Init` | `ORDER_STATE_INIT` | C++ | 0x00 |
| Executing Order | `UnitOrderState::ExecutingOrder` | `ORDER_STATE_EXECUTING_ORDER` | C++ | 0x01 |
| Ready To Execute Order | `UnitOrderState::ReadyToExecuteOrder` | `ORDER_STATE_READY_TO_EXECUTE_ORDER` | C++ | 0x02 |
| Store | `UnitOrderState::Store` | `ORDER_STATE_STORE` | C++ | 0x03 |
| Prepare Store | `UnitOrderState::PrepareStore` | `ORDER_STATE_PREPARE_STORE` | C++ | 0x04 |
| In Progress | `UnitOrderState::InProgress` | `ORDER_STATE_IN_PROGRESS` | C++ | 0x05 |
| In Transition | `UnitOrderState::InTransition` | `ORDER_STATE_IN_TRANSITION` | C++ | 0x06 |
| Issuing Path | `UnitOrderState::IssuingPath` | `ORDER_STATE_ISSUING_PATH` | C++ | 0x07 |
| Ready To Fire | `UnitOrderState::ReadyToFire` | `ORDER_STATE_READY_TO_FIRE` | C++ | 0x08 |
| Fire In Progress | `UnitOrderState::FireInProgress` | `ORDER_STATE_FIRE_IN_PROGRESS` | C++ | 0x09 |
| (unused) | `UnitOrderState::State10` | `ORDER_STATE_10` | C++/RE | 0x0A; unused in both the C++ port and the original (RE: no assignments, no comparisons) |
| Build In Progress | `UnitOrderState::BuildInProgress` | `ORDER_STATE_BUILD_IN_PROGRESS` | C++ | 0x0B |
| Path Request Cancel | `UnitOrderState::PathRequestCancel` | `ORDER_STATE_PATH_REQUEST_CANCEL` | C++ | 0x0C |
| Build Cancel | `UnitOrderState::BuildCancel` | `ORDER_STATE_BUILD_CANCEL` | C++ | 0x0D |
| Destroy | `UnitOrderState::Destroy` | `ORDER_STATE_DESTROY` | C++ | 0x0E |
| Loading In Progress | `UnitOrderState::LoadingInProgress` | `ORDER_STATE_LOADING_IN_PROGRESS` | C++ | 0x0F |
| Finish Loading | `UnitOrderState::FinishLoading` | `ORDER_STATE_FINISH_LOADING` | C++ | 0x10 |
| Unloading In Progress | `UnitOrderState::UnloadingInProgress` | `ORDER_STATE_UNLOADING_IN_PROGRESS` | C++ | 0x11 |
| Finish Unloading | `UnitOrderState::FinishUnloading` | `ORDER_STATE_FINISH_UNLOADING` | C++ | 0x12 |
| Finish Landing | `UnitOrderState::FinishLanding` | `ORDER_STATE_FINISH_LANDING` | C++ | 0x13 |
| Finish Take Off | `UnitOrderState::FinishTakeOff` | `ORDER_STATE_FINISH_TAKE_OFF` | C++ | 0x14 |
| (unused) | `UnitOrderState::State21` | `ORDER_STATE_21` | C++/RE | 0x15; unused in both the C++ port and the original (RE: no assignments, no comparisons) |
| Progress Transforming | `UnitOrderState::ProgressTransforming` | `ORDER_STATE_PROGRESS_TRANSFORMING` | C++ | 0x16 |
| Finish Transforming | `UnitOrderState::FinishTransforming` | `ORDER_STATE_FINISH_TRANSFORMING` | C++ | 0x17 |
| Clear Path | `UnitOrderState::ClearPath` | `ORDER_STATE_CLEAR_PATH` | C++ | 0x18 |
| Select Site | `UnitOrderState::SelectSite` | `ORDER_STATE_SELECT_SITE` | C++ | 0x19 |
| Build Clearing | `UnitOrderState::BuildClearing` | `ORDER_STATE_BUILD_CLEARING` | C++ | 0x1A |
| Explode | `UnitOrderState::Explode` | `ORDER_STATE_EXPLODE` | C++ | 0x1B |
| Move Init | `UnitOrderState::MoveInit` | `ORDER_STATE_MOVE_INIT` | C++ | 0x1C |
| Move Getting Path | `UnitOrderState::MoveGettingPath` | `ORDER_STATE_MOVE_GETTING_PATH` | C++ | 0x1D |
| Building Ready | `UnitOrderState::BuildingReady` | `ORDER_STATE_BUILDING_READY` | C++ | 0x1E |
| Unit Ready | `UnitOrderState::UnitReady` | `ORDER_STATE_UNIT_READY` | C++ | 0x1F |
| Expand | `UnitOrderState::Expand` | `ORDER_STATE_EXPAND` | C++ | 0x20 |
| Shrink | `UnitOrderState::Shrink` | `ORDER_STATE_SHRINK` | C++ | 0x21 |
| Tape Positioning Init | `UnitOrderState::TapePositioningInit` | `ORDER_STATE_TAPE_POSITIONING_INIT` | C++ | 0x22 |
| Tape Positioning Enter | `UnitOrderState::TapePositioningEnter` | `ORDER_STATE_TAPE_POSITIONING_ENTER` | C++ | 0x23 |
| Tape Positioning Deinit | `UnitOrderState::TapePositioningDeinit` | `ORDER_STATE_TAPE_POSITIONING_DEINIT` | C++ | 0x24 |
| Tape Positioning Leave | `UnitOrderState::TapePositioningLeave` | `ORDER_STATE_TAPE_POSITIONING_LEAVE` | C++ | 0x25 |
| Elevate | `UnitOrderState::Elevate` | `ORDER_STATE_ELEVATE` | C++ | 0x26; bridge |
| Lower | `UnitOrderState::Lower` | `ORDER_STATE_LOWER` | C++ | 0x27; bridge |
| Attack Pending | `UnitOrderState::AttackPending` | `ORDER_STATE_ATTACK_PENDING` | C++ | 0x28 |
| Attack Beginning | `UnitOrderState::AttackBeginning` | `ORDER_STATE_ATTACK_BEGINNING` | C++ | 0x29 |
| New Order | `UnitOrderState::NewOrder` | `ORDER_STATE_NEW_ORDER` | C++ | 0x2A |
| Inactive | `UnitOrderState::Inactive` | `ORDER_STATE_INACTIVE` | C++ | 0x2B |
| Placing Mines | `UnitOrderState::PlacingMines` | `ORDER_STATE_PLACING_MINES` | C++ | 0x2C |
| Removing Mines | `UnitOrderState::RemovingMines` | `ORDER_STATE_REMOVING_MINES` | C++ | 0x2D |
| Build Abort | `UnitOrderState::BuildAbort` | `ORDER_STATE_BUILD_ABORT` | C++ | 0x2E |

## Resources

| Domain term | Rust name | C++ identifier | Source | Note |
|---|---|---|---|---|
| raw (materials) | `ResourceKind::Raw`, `Cargo.raw`, `Complex.raw` | `CARGO_TYPE_RAW`, `CARGO_MATERIALS` | C++/manual | mined by `MININGST`; consumed by plants (3/turn), builders (2/turn), `TRAINHAL` (1/turn); storage `ADUMP` |
| fuel | `ResourceKind::Fuel`, `Cargo.fuel`, `Complex.fuel` | `CARGO_TYPE_FUEL`, `CARGO_FUEL` | C++ | consumed only by power plants (`POWERSTN` 6, `POWGEN` 2); storage `FDUMP` |
| gold (ore) | `ResourceKind::Gold`, `Cargo.gold`, `Complex.gold` | `CARGO_TYPE_GOLD`, `CARGO_GOLD` | C++ | refined by `COMMTWR` 5/turn → credits; storage `GOLDSM` |
| power (energy) | `Complex.power` | `Complex.power` | C++ | produced by `POWERSTN`/`POWGEN`; consumed 1/turn by plants/research; not stored |
| workers | `Complex.workers` | `Complex.workers` | C++/manual/RE | canon per the original: "workers"; the C++ token `Cargo.life` is a false friend (≠ hit points `hits`); produced by `HABITAT` (+3), spent by `TRAINHAL`/`GREENHSE`/`RESEARCH` |
| credits | `TeamUnits::gold` | `TeamUnits::gold` | C++/manual | refined gold on the team's account; spent on purchases/upgrades; not to be confused with `gold` (ore) |

> Notes: a unit's cargo type — `CargoType` (`None/Raw/Fuel/Gold/Land/Sea/Air`);
> capacity — `ATTRIB_STORAGE`; a vehicle's own fuel reserve — `ATTRIB_FUEL`
> (not to be confused with the "fuel" resource). `ResourceKind` covers only the
> 3 ore resources of the map; power/workers/credits are separate axes. Rust
> `Cargo` (`raw/fuel/gold/free_capacity`) is narrowed relative to C++
> `cargo.hpp` (`power`/`life`); **confirmed by RE**: `power`/`life` are complex
> balance deltas (`Complex.power`/`Complex.workers`), not transport cargo — the
> narrowing is semantically exact. In the original the C++ token `life` is
> called "workers".

## Teams and clans

Clans (`TeamClan`): 9 values = 8 playable clans + `Random` (0). "Alien" is
**not a clan** but a team slot (`TeamIndex::Alien` / `TeamId::ALIEN`). All
clans have the `credits` field from `SC_CLANS` = 0 (the starting credits are
set by the "Starting Credit" option, 0–250, not by the clan).

| Domain term | Rust name | C++ identifier | Source | Note |
|---|---|---|---|---|
| Random clan | `TeamClan::Random` | `TEAM_CLAN_RANDOM` (id `"Random"`) | enums.rs:214 / enums.hpp:171 | 0x00; a pseudo-choice — replaced at match start with a random clan 1–8 (`Randomizer_Generate(8)+1`) |
| The Chosen | `TeamClan::TheChosen` | `TEAM_CLAN_THE_CHOSEN` (id `"Clan A"`) | enums.rs:216 / manual.txt:700 | EN "The Chosen"; air units |
| Crimson Path | `TeamClan::CrimsonPath` | `TEAM_CLAN_CRIMSON_PATH` (id `"Clan B"`) | enums.rs:217 / manual.txt:708 | EN "Crimson Path"; navy |
| Von Griffin | `TeamClan::VonGriffin` | `TEAM_CLAN_VON_GRIFFIN` (id `"Clan C"`) | enums.rs:218 / manual.txt:717 | EN "Von Griffin"; reconnaissance/stealth |
| Ayers Hand | `TeamClan::AyersHand` | `TEAM_CLAN_AYERS_HAND` (id `"Clan D"`) | enums.rs:219 / manual.txt:729 | EN "Ayers Hand" (no apostrophe; the manual has "Ayer's Hand"); missile units |
| Musashi | `TeamClan::Musashi` | `TEAM_CLAN_MUSASHI` (id `"Clan E"`) | enums.rs:220 / manual.txt:736 | EN "Musashi"; heavy armor |
| Sacred Eight | `TeamClan::SacredEight` | `TEAM_CLAN_SACRED_EIGHTS` (id `"Clan F"`) | enums.rs:221 / manual.txt:745 | EN "Sacred Eight" (singular); fast attack |
| Seven Knights | `TeamClan::SevenKnights` | `TEAM_CLAN_7_KNIGHTS` (id `"Clan G"`) | enums.rs:222 / manual.txt:756 | EN "Seven Knights"; static defense |
| Axis Inc. | `TeamClan::AxisInc` | `TEAM_CLAN_AXIS_INC` (id `"Clan H"`) | enums.rs:223 / manual.txt:763 | EN "Axis Inc."; production |

> The `"Clan A"…"Clan H"` ids are keys of the `SC_CLANS` resource
> (`resource_manager.cpp:90-98`); the displayed clan names live in the `name`
> block of the `SC_CLANS` resource itself (encrypted in `PATCHES.RES`).

Short bonus summary (`description.en-US` from `SC_CLANS`): The Chosen — "Better
Air Units", Crimson Path — "Better Sea Units", Von Griffin — "Improved
Espionage", Ayer's Hand — "Better Missile Units", Musashi — "Better Armored
Vehicles", Sacred Eight — "Better Fast Units", Seven Knights — "Better Defense",
Axis Inc. — "Extra constructors and engineers". There are **no** full lore
descriptions in `SC_CLANS` — they are in the manual (`manual.txt` L700–769, the
"CLAN ORIGINS" section).

### Teams (TeamKind / TeamIndex / Opponent)

| Domain term | Rust name | C++ identifier | Source | Note |
|---|---|---|---|---|
| Empty (no player) | `TeamKind::None` | `TEAM_TYPE_NONE` | enums.rs:146 / enums.hpp:164 | 0; an empty team slot |
| Player (local) | `TeamKind::Player` | `TEAM_TYPE_PLAYER` | enums.rs:147 / enums.hpp:165 | 1; a human at this client (in hot-seat — any human) |
| Computer | `TeamKind::Computer` | `TEAM_TYPE_COMPUTER` | enums.rs:148 / enums.hpp:166 | 2; the AI is simulated by the server |
| Remote player | `TeamKind::Remote` | `TEAM_TYPE_REMOTE` | enums.rs:149 / enums.hpp:167 | 3; another client on the network |
| Eliminated | `TeamKind::Eliminated` | `TEAM_TYPE_ELIMINATED` | enums.rs:150 / enums.hpp:168 | 4; the team is destroyed |
| Red team | `TeamIndex::Red` / `TeamId::RED` | `PLAYER_TEAM_RED` | enums.rs:170 / enums.hpp:155 | 0x00; the color bit `HASH_TEAM_RED` 0x2000 |
| Green team | `TeamIndex::Green` / `TeamId::GREEN` | `PLAYER_TEAM_GREEN` | enums.rs:171 / enums.hpp:156 | 0x01; `HASH_TEAM_GREEN` 0x1000 |
| Blue team | `TeamIndex::Blue` / `TeamId::BLUE` | `PLAYER_TEAM_BLUE` | enums.rs:172 / enums.hpp:157 | 0x02; `HASH_TEAM_BLUE` 0x800 |
| Gray team | `TeamIndex::Gray` / `TeamId::GRAY` | `PLAYER_TEAM_GRAY` | enums.rs:173 / enums.hpp:158 | 0x03; `HASH_TEAM_GRAY` 0x400 |
| Aliens (neutrals) | `TeamIndex::Alien` / `TeamId::ALIEN` | `PLAYER_TEAM_ALIEN` | enums.rs:174 / enums.hpp:159 | 0x04; the pseudo-team of neutral/abandoned units; `HASH_TEAM_DERELICT` 0x8000 |
| (team count) | `TeamId::MAX` | `PLAYER_TEAM_MAX` | enums.rs:179 / enums.hpp:160 | 5; not a team but the upper bound |
| Clueless (AI difficulty) | `Opponent::Clueless` | `OPPONENT_TYPE_CLUELESS` | enums.rs:233 / enums.hpp:184 | 0; AI: no advanced strategies, a −25 % penalty to building/mining |
| Apprentice | `Opponent::Apprentice` | `OPPONENT_TYPE_APPRENTICE` | enums.rs:234 / enums.hpp:185 | 1; basic AI, no penalties |
| Average | `Opponent::Average` | `OPPONENT_TYPE_AVERAGE` | enums.rs:235 / enums.hpp:186 | 2; advanced strategies |
| Expert | `Opponent::Expert` | `OPPONENT_TYPE_EXPERT` | enums.rs:236 / enums.hpp:187 | 3; the smartest available AI |
| Master | `Opponent::Master` | `OPPONENT_TYPE_MASTER` | enums.rs:237 / enums.hpp:188 | 4; +25 % to production and mining |
| God | `Opponent::God` | `OPPONENT_TYPE_GOD` | enums.rs:238 / enums.hpp:189 | 5; +50 % to production and mining |

### Play modes, victory, mission categories

| Domain term | Rust name | C++ identifier | Source | Note |
|---|---|---|---|---|
| Turn-based mode | `PlayMode::TurnBased` | `PLAY_MODE_TURN_BASED` | enums.rs:248 / enums.hpp:224 | 0; each player moves in turn |
| Simultaneous moves mode | `PlayMode::SimultaneousMoves` | `PLAY_MODE_SIMULTANEOUS_MOVES` | enums.rs:249 / enums.hpp:225 | 1; everyone moves at once (real-time within the turn) |
| (undefined) | `PlayMode::Unknown` | `PLAY_MODE_UNKNOWN` | enums.rs:250 / enums.hpp:226 | 2; a service guard at load/setup, not a UI variant |
| Duration victory | `VictoryType::Duration` | `VICTORY_TYPE_DURATION` | enums.rs:257 / enums.hpp:219 | 0; on reaching the turn limit the player with the most points wins |
| Score victory | `VictoryType::Score` | `VICTORY_TYPE_SCORE` | enums.rs:258 / enums.hpp:220 | 1; the first to reach the score goal (1 point/turn per running `GREENHSE`) wins |
| (mission category) | `MissionCategory::Custom`… | `MISSION_CATEGORY_CUSTOM`… | victory.rs:13 / mission.hpp:31 | not `PlayMode`; 8 values: Custom/Training/Campaign/HotSeat/Multiplayer/Demo/Scenario/MultiPlayerScenario |
| (save type) | `FileType::Custom`… | save.md `FileType` | enums.rs:264 / save.md | the 10 V70 header values; the mapping in `MissionCategory::from_file_type` |

### Research (ResearchTopic)

The topic order matches the first 8 `ATTRIB_*` attributes
(`unit_values.rs:38-52`): each topic improves the matching attribute of all new
units.

| Domain term | Rust name | C++ identifier | Source | Note |
|---|---|---|---|---|
| Attack | `ResearchTopic::Attack` | `RESEARCH_TOPIC_ATTACK` | enums.rs:316 / enums.hpp:237 | 0 = `ATTRIB_ATTACK` |
| Shots | `ResearchTopic::Shots` | `RESEARCH_TOPIC_SHOTS` | enums.rs:317 / enums.hpp:238 | 1 = `ATTRIB_ROUNDS` |
| Range | `ResearchTopic::Range` | `RESEARCH_TOPIC_RANGE` | enums.rs:318 / enums.hpp:239 | 2 = `ATTRIB_RANGE` |
| Armor | `ResearchTopic::Armor` | `RESEARCH_TOPIC_ARMOR` | enums.rs:319 / enums.hpp:240 | 3 = `ATTRIB_ARMOR` |
| Hits | `ResearchTopic::Hits` | `RESEARCH_TOPIC_HITS` | enums.rs:320 / enums.hpp:241 | 4 = `ATTRIB_HITS` |
| Speed | `ResearchTopic::Speed` | `RESEARCH_TOPIC_SPEED` | enums.rs:321 / enums.hpp:242 | 5 = `ATTRIB_SPEED` |
| Scan | `ResearchTopic::Scan` | `RESEARCH_TOPIC_SCAN` | enums.rs:322 / enums.hpp:243 | 6 = `ATTRIB_SCAN` |
| Cost | `ResearchTopic::Cost` | `RESEARCH_TOPIC_COST` | enums.rs:323 / enums.hpp:244 | 7 = `ATTRIB_TURNS`; reduces the build time |

### Clan characteristics (bonuses/penalties from `SC_CLANS`)

The full table — `CLAN_TRADEOFFS` in
`game-client/crates/max_core/src/unit_values_tables.in:200` (`(clan, unit,
attribute, delta)` tuples, 95 entries; applied in
`ResourceManager_SetClanUpgradesFromClans` / `unit_values::apply_clan_tradeoffs`).

| Clan | Archetype | Bonuses (unit → attributes) |
|---|---|---|
| The Chosen | aviation | `AIRPLT` −5 build turns; `Bomber` +4 attack, −1 turn; `Fighter` +1 range, −1 turn; `AirTransport` +4 speed; `AWAC` +2 scan |
| Crimson Path | navy | `SHIPYARD` −5 turns; `Submarine` +4 attack, +2 speed, −1 turn; `Gunboat` +2 armor, +4 hits, +1 range; `Escort`/`Corvette`/`SeaTransport`/`CargoShip` +2 speed; `MissileCruiser` +1 range, −1 turn |
| Von Griffin | reconnaissance | `Radar` +6 scan; `Scout` +2 attack/speed/scan; `Scanner` +4 scan, +1 speed; `AWAC` +4 scan, +2 speed; `Submarine` +4 attack, +2 speed, +2 scan; `Infiltrator` +1 scan/speed, +2 experience, −1 turn; `APC` +1 armor, +2 hits, +2 speed |
| Ayers Hand | missiles | `RocketLauncher`, `MissileCrawler`, `MissileLauncher` (the turret), `MissileCruiser`: +2 attack, +1 range, −2 turns |
| Musashi | heavy armor | `Tank` +4 attack, +2 armor, +4 hits, +1 speed; `GunTurret` +4/+2/+4; `Gunboat` +4 attack, +2 armor, +8 hits, +1 range; `APC` +2 armor, +4 hits, +1 speed |
| Sacred Eight | fast attack | `AssaultGun` +4 attack, +2 speed, +1 range, −2 turns; `Scout` +2 attack, +2 speed; `Bomber` +2 attack, +2 speed; `MobileAntiAir` +1 range, +2 speed; `Escort` +1 range, +2 speed; `Corvette` +2 attack, +2 speed |
| Seven Knights | defense | `GunTurret` +4 attack, +2 armor, +4 hits; `Artillery` +2 attack, +1 range; `AntiAir` +2 attack, +1 range; `MissileLauncher` +2 attack, +1 range, −1 turn; `LandMine` +8 attack; `SeaMine` +8 attack; `Radar` +2 scan |
| Axis Inc. | production | `LIGHTPLT` −2 turns, `LANDPLT` −4 build turns |

> The archetypes are confirmed by the clan→AI-strategy mapping in
> `ai/strategy.rs:1233-1237` and by the tests (`team.rs`, `production.rs`,
> `unit_values.rs`).

## Miscellaneous

| Domain term | Rust name | C++ identifier | Source | Note |
|---|---|---|---|---|
