//! Menu item construction: which commands a unit type offers.
//!
//! Split from `unitmenu` under HR-2.2; behaviour-neutral.

use super::*;

/// The set of items by unit type — C++ `UnitsManager_PopupCallbacks[i].init`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InitKind {
    /// `UnitsManager_Popup_InitCommons` — common items only.
    Commons,
    /// `InitSurveyor` — `Auto`.
    Surveyor,
    /// `InitMilitary` — `attack`.
    Military,
    /// `InitInfiltrator` — `disable`, `steal`, `attack`.
    Infiltrator,
    /// `InitReloaders` — `reload`.
    Reloaders,
    /// `InitMineLayers` — `place`, `remove`.
    MineLayers,
    /// `InitRepair` — `repair`.
    Repair,
    /// `InitBuilders` — `Build`/`stop`.
    Builders,
    /// `InitFactories` — `Build`, `start`/`stop`.
    Factories,
    /// `InitRecreationCenter` — `start` when the power is off.
    RecreationCenter,
    /// `InitMiningStation` — `allocate`/`start` + `stop`.
    MiningStation,
    /// `InitEcoSphere` — `start`/`stop`.
    EcoSphere,
    /// `InitResearch` — `resrch` + `stop`, or `start`.
    Research,
    /// `InitPowerGenerators` — `start`/`stop`.
    PowerGenerators,
    /// `InitRemove` — `remove`/`stop` (bulldozer).
    Remove,
    /// `InitMaster` — the master builder `start`.
    Master,
    /// `InitGoldRefinery` — `start`/`stop` + `buy upg` (for `COMMTWR` — the same
    /// function, `unitinfo.cpp:456`).
    GoldRefinery,
    /// `InitRepairShops` — `activate` + `load`.
    RepairShops,
}

/// The `UnitInfo::Init` table (`unitinfo.cpp:454-582`): type → item set.
pub(crate) fn init_kind(unit_type: UnitType) -> InitKind {
    use UnitType::*;

    match unit_type {
        // `COMMTWR` → `UnitsManager_PopupCallbacks[22]` (`unitinfo.cpp:456`).
        GoldRefinery => InitKind::GoldRefinery,
        PowerStation | PowerGenerator => InitKind::PowerGenerators,
        Barracks | Depot | Hangar | Dock => InitKind::RepairShops,
        MaterialStorage | FuelStorage => InitKind::Commons,
        Shipyard | LightVehiclePlant | HeavyVehiclePlant | AirUnitsPlant | TrainingHall => {
            InitKind::Factories
        }
        ResearchCentre => InitKind::Research,
        EcoSphere => InitKind::EcoSphere,
        RecreationCenter => InitKind::RecreationCenter,
        // `UnitsManager_PopupCallbacks[3]` (`InitMilitary`): the complete oracle
        // list — `GUNTURRT`…`ALNPLANE`, including `SCOUT` (`unitinfo.cpp:499-522`).
        // Without `Scout` here it fell through to `InitCommons` and its popup had
        // no `attack` item at all (manual-run defect: the Scout could not attack).
        // `SCANNER` is *not* military: the oracle maps it to callbacks `[1]`
        // (`InitCommons` with the `IsReady` test, `unitinfo.cpp:546-549`).
        GunTurret | AntiAir | Artillery | MissileLauncher | Scout | Tank | AssaultGun
        | RocketLauncher | MissileCrawler | MobileAntiAir | Infantry | Escort | Corvette
        | Gunboat | Submarine | MissileCruiser | Fighter | Bomber | Juggernaut | AlienTank
        | AlienAssaultGun | AlienPlane => InitKind::Military,
        // `SCANNER`/`GOLDTRCK` → `UnitsManager_PopupCallbacks[1]` — common items.
        Scanner | GoldTruck => InitKind::Commons,
        MiningStation => InitKind::MiningStation,
        MasterBuilder => InitKind::Master,
        Constructor | Engineer => InitKind::Builders,
        MineLayer | SeaMineLayer => InitKind::MineLayers,
        Surveyor => InitKind::Surveyor,
        GoldVault => InitKind::GoldRefinery,
        SupplyTruck | CargoShip => InitKind::Reloaders,
        Bulldozer => InitKind::Remove,
        RepairUnit => InitKind::Repair,
        FuelTruck => InitKind::Commons,
        ArmouredPersonnelCarrier | SeaTransport | AirTransport => InitKind::RepairShops,
        Infiltrator => InitKind::Infiltrator,
        // `default:` — `UnitsManager_PopupCallbacks[0]` (`InitCommons`).
        _ => InitKind::Commons,
    }
}

/// The screen a **double click** opens directly (QoL, owner decision
/// 2026-12-11).
///
/// The target is the oracle command-menu item of hotkey `1`, i.e. the first
/// action the two-click selection offers in C++:
///
/// * `Build` — `UnitsManager_Popup_OnClick_Build` (`units_manager.cpp:816-831`)
///   for `CONSTRCT`/`ENGINEER` and every factory
///   (`units_manager.cpp:869-885`), opening `BuildMenu`;
/// * `Activate` — `UnitsManager_Popup_OnClick_Activate`
///   (`units_manager.cpp:997-1009`) for `HANGAR`/`DOCK`/`DEPOT`/`BARRACKS` and
///   the transports (`units_manager.cpp:1022-1033`), opening `RepairShopMenu`;
/// * `allocate` — `UnitsManager_Popup_OnClick_PowerOnAllocate`
///   (`units_manager.cpp:1035-1046`) for `MININGST`, opening `AllocMenu`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectScreen {
    /// `BuildMenu` (`UnitsManager_Popup_OnClick_Build`).
    Build,
    /// `RepairShopMenu` (`UnitsManager_Popup_OnClick_Activate`).
    RepairShop,
    /// `AllocMenu` (`UnitsManager_Popup_OnClick_PowerOnAllocate`).
    Allocate,
}

/// The direct double-click screen of the unit, or `None` when the oracle's
/// popup would not offer the corresponding item either.
///
/// The state gates mirror the item registration:
///
/// * a builder in `ORDER_BUILD` registers `stop`, not `Build`
///   (`units_manager.cpp:716-726`) — the double click keeps the command menu;
/// * a factory in `ORDER_STATE_UNIT_READY` does not build a popup at all: it
///   launches the ready unit (`UnitsManager_Popup_PlaceNewUnit`,
///   `units_manager.cpp:869-872`);
/// * a powered-off repair shop / mine registers `start`, not
///   `activate`/`allocate` (`units_manager.cpp:1022-1033`, `:1048-1058`).
pub fn direct_screen(unit: &UnitInfo) -> Option<DirectScreen> {
    if !can_open(unit) {
        return None;
    }

    match init_kind(unit.unit_type) {
        InitKind::Builders => {
            let building = unit.orders == UnitOrder::Build
                && unit.state != UnitOrderState::BuildCancel
                && unit.state != UnitOrderState::BuildAbort;

            // After completion the builder is still leaving the site: the exit
            // order changes `orders` to `Activate`/`AwaitTapePositioning` (the
            // Constructor) or to `Move` (the Engineer, via `ActivateEngineer`).
            // The oracle popup then registers `Build` again, but the builder is
            // not free to start another construction — a direct `BuildMenu` here
            // was the owner's "double click on a finished builder reopens the
            // build selection" defect. `builder_leaving_site` covers the Move
            // tail through the still-waiting building.
            let leaving = matches!(
                unit.orders,
                UnitOrder::Activate | UnitOrder::AwaitTapePositioning
            ) || matches!(
                unit.state,
                UnitOrderState::InTransition
                    | UnitOrderState::TapePositioningInit
                    | UnitOrderState::TapePositioningEnter
                    | UnitOrderState::TapePositioningDeinit
                    | UnitOrderState::TapePositioningLeave
            );

            (!building && !leaving).then_some(DirectScreen::Build)
        }
        InitKind::Factories => {
            (unit.state != UnitOrderState::UnitReady).then_some(DirectScreen::Build)
        }
        InitKind::RepairShops => {
            (unit.orders != UnitOrder::PowerOff).then_some(DirectScreen::RepairShop)
        }
        InitKind::MiningStation => {
            (unit.orders != UnitOrder::PowerOff).then_some(DirectScreen::Allocate)
        }
        _ => None,
    }
}

/// Whether a mobile builder is still **releasing a completed construction site**.
///
/// After `SpawnNewUnit` the building waits in `Idle`/`BuildingReady` while its
/// parent is the builder; the builder's own exit runs through `Activate` →
/// `AwaitTapePositioning` → `Move` (`UnitsManager_ProcessOrderActivate`,
/// `units_manager.cpp:2916-2926`/`:3407-3418`) and the building unfolds only once
/// the builder is outside its footprint (`UnitsManager_BuildingReady`, `:4183-4252`).
/// During that tail the oracle popup registers `Build` again, but starting a new
/// construction there would abandon the site the building is still waiting on —
/// the owner's finished-builder click must not reopen the build selection.
///
/// The check is state-aware because after `ActivateEngineer` the builder's own
/// `parent_unit` is already cleared while the finished building still points to it.
pub fn builder_leaving_site(state: StateRef<'_>, builder: UnitId, unit: &UnitInfo) -> bool {
    if !max_core::production::is_mobile_builder(unit.unit_type) {
        return false;
    }

    if matches!(
        unit.orders,
        UnitOrder::Activate | UnitOrder::AwaitTapePositioning
    ) {
        return true;
    }

    if matches!(
        unit.state,
        UnitOrderState::InTransition
            | UnitOrderState::TapePositioningInit
            | UnitOrderState::TapePositioningEnter
            | UnitOrderState::TapePositioningDeinit
            | UnitOrderState::TapePositioningLeave
    ) {
        return true;
    }

    // The finished building still waits for this builder's exit.
    state.unit_ids_in_order().into_iter().any(|id| {
        state.unit(id).is_some_and(|building| {
            building.team == unit.team
                && building.parent_unit == Some(builder)
                && building.orders == UnitOrder::Idle
                && building.state == UnitOrderState::BuildingReady
        })
    })
}

/// `UnitInfo::HasUpgradeableAttributes` (`unitinfo.cpp:1403`).
pub(crate) fn has_upgradeable_attributes(state: StateRef<'_>, unit: &UnitInfo) -> bool {
    let Some(team_units) = state.team_units().get(unit.team.0 as usize) else {
        return false;
    };
    let current = team_units.current_unit_values(unit.unit_type as u16);
    let base = &unit.base_values;

    let better = |attribute: u8| base.get_attribute(attribute) < current.get_attribute(attribute);

    better(ATTRIB_HITS)
        || better(ATTRIB_ATTACK)
        || better(ATTRIB_ARMOR)
        || better(ATTRIB_SPEED)
        || better(ATTRIB_RANGE)
        || better(ATTRIB_ROUNDS)
        || better(ATTRIB_SCAN)
        || better(ATTRIB_AMMO)
        // Fewer turns to build is also an upgrade (`ATTRIB_TURNS`).
        || (base.get_attribute(ATTRIB_TURNS) > current.get_attribute(ATTRIB_TURNS)
            && current.get_attribute(ATTRIB_TURNS) >= 1)
}

/// `UnitInfo::IsUpgradeAvailable` (`unitinfo.cpp:1423`): stationary only.
pub fn is_upgrade_available(state: StateRef<'_>, unit: &UnitInfo) -> bool {
    !unit.is_mobile() && has_upgradeable_attributes(state, unit)
}

/// Common items — `UnitsManager_Popup_InitCommons` (`units_manager.cpp:543`).
pub(crate) fn init_commons(state: StateRef<'_>, unit: &UnitInfo, items: &mut Vec<UnitMenuItem>) {
    let order = unit.orders;

    // `Manual`: simultaneous moves only, with ammo and not a commando.
    if state.play_mode() == PlayMode::SimultaneousMoves
        && unit.base_values.get_attribute(ATTRIB_AMMO) > 0
        && unit.unit_type != UnitType::Infiltrator
    {
        items.push(UnitMenuItem::new(
            ItemId::Manual,
            "Manual",
            '4',
            unit.disabled_reaction_fire,
        ));
    }

    // `x-fer`: for units with cargo `RAW..GOLD`, except `CLEAR`/`BUILD`.
    let cargo = cargo_type_of(unit.unit_type);
    if (cargo as u8) > (CargoType::None as u8)
        && (cargo as u8) <= (CargoType::Gold as u8)
        && order != UnitOrder::Clear
        && order != UnitOrder::Build
    {
        items.push(UnitMenuItem::new(ItemId::Transfer, "x-fer", '3', false));
    }

    // `enter`: for mobile ones, except `CLEAR`/`BUILD`.
    if unit.environment().is_some() && order != UnitOrder::Clear && order != UnitOrder::Build {
        items.push(UnitMenuItem::new(ItemId::Enter, "enter", '5', false));
    }

    // `stop`: only when there is a route.
    if unit.path.is_some() && order != UnitOrder::Clear && order != UnitOrder::Build {
        items.push(UnitMenuItem::new(ItemId::Stop, "stop", '7', false));
    }

    // `upgrade`/`Upg. All`.
    if is_upgrade_available(state, unit) {
        items.push(UnitMenuItem::new(ItemId::Upgrade, "upgrade", '5', false));
        items.push(UnitMenuItem::new(
            ItemId::UpgradeAll,
            "Upg. All",
            '6',
            false,
        ));
    }

    // `sentry` + `Done`.
    if unit.flags & unit_flags::SENTRY_UNIT != 0 {
        if unit.unit_type != UnitType::Infiltrator {
            match order {
                UnitOrder::Sentry => {
                    items.push(UnitMenuItem::new(ItemId::Sentry, "sentry", '8', true))
                }
                UnitOrder::Await => {
                    items.push(UnitMenuItem::new(ItemId::Sentry, "sentry", '8', false))
                }
                _ => {}
            }
        }

        items.push(UnitMenuItem::new(ItemId::Done, "Done", '9', false));
    }

    // `remove` — building self-destruct (`UnitsManager_SelfDestructMenu`).
    if !unit.is_mobile() {
        items.push(UnitMenuItem::new(
            ItemId::RemoveStationary,
            "remove",
            '0',
            false,
        ));
    }
}

pub(crate) fn power_items(unit: &UnitInfo, on_caption: &str, items: &mut Vec<UnitMenuItem>) {
    if unit.orders == UnitOrder::PowerOff {
        items.push(UnitMenuItem::new(ItemId::PowerOn, on_caption, '2', false));
    } else {
        items.push(UnitMenuItem::new(ItemId::PowerOff, "stop", '7', false));
    }
}

/// Items by unit type (`UnitsManager_Popup_Init*`).
///
/// `false` — do not add the common items: in C++ `UnitsManager_Popup_InitFactories`
/// for a factory with a ready unit calls `PlaceNewUnit` and exits without building the popup.
pub(crate) fn init_for_kind(
    kind: InitKind,
    unit: &UnitInfo,
    items: &mut Vec<UnitMenuItem>,
) -> bool {
    match kind {
        InitKind::Commons => {}
        InitKind::Surveyor => {
            items.push(UnitMenuItem::new(
                ItemId::Auto,
                "Auto",
                '1',
                unit.auto_survey,
            ));
        }
        InitKind::Military => {
            // `UnitsManager_Popup_OnClick_TargetingMode` (`units_manager.cpp:617`).
            items.push(UnitMenuItem::new(ItemId::Attack, "attack", '3', false));
        }
        InitKind::Infiltrator => {
            // `UnitsManager_Popup_InitInfiltrator` (`units_manager.cpp:932`):
            // `disable`/`steal` — cursor modes 9/8, `attack` — targeting.
            items.push(UnitMenuItem::new(ItemId::Disable, "disable", '1', false));
            items.push(UnitMenuItem::new(ItemId::Steal, "steal", '2', false));
            items.push(UnitMenuItem::new(ItemId::Attack, "attack", '3', false));
        }
        InitKind::Reloaders => {
            items.push(UnitMenuItem::new(ItemId::Reload, "reload", '1', false));
        }
        InitKind::MineLayers => {
            items.push(UnitMenuItem::new(
                ItemId::PlaceMine,
                "place",
                '1',
                unit.laying_state == 2,
            ));
            items.push(UnitMenuItem::new(
                ItemId::RemoveMine,
                "remove",
                '0',
                unit.laying_state == 1,
            ));
        }
        InitKind::Repair => {
            items.push(UnitMenuItem::new(ItemId::Repair, "repair", '1', false));
        }
        InitKind::Builders => {
            if unit.orders == UnitOrder::Build
                && unit.state != UnitOrderState::BuildCancel
                && unit.state != UnitOrderState::BuildAbort
            {
                // C++ `UnitsManager_Popup_OnClick_SelectBuildSite` →
                // `GameManager_SelectBuildSite`: cancels the current construction —
                // `ORDER_BUILD` + `ORDER_STATE_BUILD_CANCEL`
                // (`UnitInfo::CancelBuilding` for a mobile builder clears
                // `build_list`/`build_time` and returns `ORDER_AWAIT`).
                items.push(UnitMenuItem::new(ItemId::StopBuild, "stop", '7', false));
            } else {
                items.push(UnitMenuItem::new(ItemId::Build, "Build", '1', false));
            }
        }
        InitKind::Factories => {
            // C++: for a factory with a ready unit the popup is not built at all —
            // `UnitsManager_Popup_PlaceNewUnit` places the unit immediately.
            if unit.state == UnitOrderState::UnitReady {
                return false;
            }

            items.push(UnitMenuItem::new(ItemId::Build, "Build", '1', false));

            if unit.orders == UnitOrder::HaltBuilding || unit.orders == UnitOrder::HaltBuilding2 {
                // C++ `UnitsManager_Popup_OnClick_BuildOrder` → `UnitInfo::BuildOrder`:
                // `ORDER_BUILD` + `ORDER_STATE_INIT` (the queue and `build_time`
                // are preserved by the stop), then `StartBuilding`.
                items.push(UnitMenuItem::new(ItemId::StartBuild, "start", '2', false));
            } else if unit.orders == UnitOrder::Build
                && unit.state != UnitOrderState::BuildCancel
                && unit.state != UnitOrderState::BuildAbort
            {
                items.push(UnitMenuItem::new(ItemId::StopBuild, "stop", '7', false));
            }
        }
        InitKind::RecreationCenter => {
            if unit.orders == UnitOrder::PowerOff {
                items.push(UnitMenuItem::new(ItemId::PowerOn, "start", '2', false));
            }
        }
        InitKind::MiningStation => {
            if unit.orders == UnitOrder::PowerOff {
                items.push(UnitMenuItem::new(ItemId::PowerOn, "start", '2', false));
            } else {
                items.push(UnitMenuItem::new(ItemId::Allocate, "allocate", '1', false));
                items.push(UnitMenuItem::new(ItemId::PowerOff, "stop", '7', false));
            }
        }
        InitKind::EcoSphere => {
            // `UnitsManager_Popup_InitEcoSphere` (`units_manager.cpp:1060-1066`)
            // tests `orders == POWER_ON`, unlike PowerGenerators/GoldRefinery,
            // whose predicate is `POWER_OFF` (`:1071-1080`). A mission eco-sphere
            // stored in `AWAIT` (`SAVE1.CAM` `GREENHSE(91,53)`) is **off**: its
            // menu offers "start", not "stop".
            if unit.orders == UnitOrder::PowerOn {
                items.push(UnitMenuItem::new(ItemId::PowerOff, "stop", '7', false));
            } else {
                items.push(UnitMenuItem::new(ItemId::PowerOn, "start", '2', false));
            }
        }
        InitKind::Research => {
            if unit.orders == UnitOrder::PowerOn {
                items.push(UnitMenuItem::new(ItemId::Research, "resrch", '1', false));
                items.push(UnitMenuItem::new(ItemId::PowerOff, "stop", '7', false));
            } else {
                items.push(UnitMenuItem::new(ItemId::PowerOn, "start", '2', false));
            }
        }
        InitKind::PowerGenerators => power_items(unit, "start", items),
        InitKind::Remove => {
            // `UnitsManager_Popup_InitRemove` (`units_manager.cpp:1123`):
            // in `ORDER_CLEAR` — `stop` (`_(bc20)`), otherwise `remove` (`_(9737)`).
            if unit.orders == UnitOrder::Clear {
                items.push(UnitMenuItem::new(ItemId::StopRemove, "stop", '7', false));
            } else {
                items.push(UnitMenuItem::new(
                    ItemId::RemoveRubble,
                    "remove",
                    '0',
                    false,
                ));
            }
        }
        InitKind::Master => {
            // `UnitsManager_FindValidPowerGeneratorPosition` (the master builder site
            // check) is not ported — there is no item, as with
            // `is_placeable == false`.
        }
        InitKind::GoldRefinery => {
            power_items(unit, "start", items);
            items.push(UnitMenuItem::new(ItemId::BuyUpgrade, "buy upg", '1', false));
        }
        InitKind::RepairShops => {
            let caption = if unit.orders == UnitOrder::PowerOff {
                "start"
            } else {
                "activate"
            };
            // `UnitsManager_Popup_InitRepairShops` (`units_manager.cpp:1022-1033`):
            // the item is registered unconditionally (`RegisterButton(..., false, ...)`),
            // for `ORDER_POWER_OFF` it powers the shop on and otherwise opens
            // `RepairShopMenu` — the slot list where the player picks the stored unit
            // to release ([`crate::repairshopmenu`], the manual-run defect "Activate
            // unloads the first one"). The release itself is
            // [`crate::App::repair_shop_activate`] (`repairshopmenu.cpp:661-690`).
            items.push(UnitMenuItem::new(ItemId::Activate, caption, '1', false));
            // `UnitsManager_Popup_OnClick_Load` (`units_manager.cpp:1011`):
            // mode 7 toggle; boarding — `GameManager_ProcessMouse`
            // (CURSOR_LOAD, `game_manager.cpp:6807-6842`).
            items.push(UnitMenuItem::new(ItemId::Load, "load", '2', false));
        }
    }

    true
}

/// Menu item list of a unit — C++ `popup->init(unit, &GameManager_PopupButtons)`.
///
/// An empty list — the menu does not open (C++ `popup_count == 0`).
pub fn items_for(state: StateRef<'_>, unit: &UnitInfo) -> Vec<UnitMenuItem> {
    let mut items = Vec::new();

    if init_for_kind(init_kind(unit.unit_type), unit, &mut items) {
        init_commons(state, unit, &mut items);
    }
    // `UnitsManager_RegisterButton`: stable insertion by ascending key.
    items.sort_by_key(|item| key_code(item.hotkey));

    items
}

/// Opening condition — C++ `GameManager_InitPopupButtons` (`game_manager.cpp:3576`).
pub fn can_open(unit: &UnitInfo) -> bool {
    unit.orders != UnitOrder::Disable
        && (!(unit.is_ground() || unit.is_amphibious()) || unit.state != UnitOrderState::UnitReady)
}

/// Whether a command key may act on the unit — the guards of
/// `GameManager_ProcessPopupMenuInput` (`game_manager.cpp:2607-2653`).
///
/// The oracle reaches that matcher from the `default:` arm of
/// `GameManager_ProcessKey` for every key a global shortcut did not take. When the
/// command popup is **closed** it still builds the item list on the fly, matches the
/// key and calls the item's handler (`:2661-2692`): the popup keys are therefore
/// global unit-command hotkeys, not only keys of an open menu.
///
/// The extra order-state gates are exactly the `switch` at `:2623-2653`:
/// `MOVE`/`MOVE_TO_UNIT`/`MOVE_TO_ATTACK` only while `EXECUTING_ORDER`, `BUILD` only
/// while `BUILD_IN_PROGRESS`, `POWER_ON`/`POWER_OFF` only while `EXECUTING_ORDER`,
/// `CLEAR` only while `IN_PROGRESS`; every other order is accepted.
pub fn accepts_command_keys(unit: &UnitInfo) -> bool {
    if !can_open(unit) {
        return false;
    }

    match unit.orders {
        UnitOrder::Sentry => true,
        UnitOrder::Move | UnitOrder::MoveToUnit | UnitOrder::MoveToAttack => {
            unit.state == UnitOrderState::ExecutingOrder
        }
        UnitOrder::Build => unit.state == UnitOrderState::BuildInProgress,
        UnitOrder::PowerOn | UnitOrder::PowerOff => unit.state == UnitOrderState::ExecutingOrder,
        UnitOrder::Clear => unit.state == UnitOrderState::InProgress,
        _ => true,
    }
}

/// Index of the item triggered by a printable key, or `None`.
///
/// Oracle: `GameManager_ProcessPopupMenuInput` (`game_manager.cpp:2670-2680`) walks
/// the buttons in display order and compares the upper-cased key with the position
/// character **or** the first character of the caption. The comparison is per item:
/// an earlier item's caption can win over a later item's position character.
pub fn item_index_by_key(items: &[UnitMenuItem], key: char) -> Option<usize> {
    let upper = key.to_ascii_uppercase();

    items.iter().position(|item| {
        item.hotkey.eq_ignore_ascii_case(&upper)
            || item
                .caption
                .chars()
                .next()
                .is_some_and(|first| first.eq_ignore_ascii_case(&upper))
    })
}
