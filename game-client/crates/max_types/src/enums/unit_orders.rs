//! Unit order and order-state enums (`UnitOrderType`, `UnitOrderStateType`).
//!
//! Split from `enums` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Unit orders
// ---------------------------------------------------------------------------

enum_u8! {
    /// Internal unit order — C++ `UnitOrderType` / save.md `OrderType`.
    ///
    /// Not to be confused with `Order` (`max_core::order`) — the client command to the server.
    UnitOrder {
        Await = 0x00,
        Transform = 0x01,
        Move = 0x02,
        Fire = 0x03,
        Build = 0x04,
        Activate = 0x05,
        NewAllocate = 0x06,
        PowerOn = 0x07,
        PowerOff = 0x08,
        Explode = 0x09,
        Unload = 0x0A,
        Clear = 0x0B,
        Sentry = 0x0C,
        Land = 0x0D,
        TakeOff = 0x0E,
        Load = 0x0F,
        Idle = 0x10,
        Repair = 0x11,
        /// `ORDER_17` (0x12): the name was not recovered in C++; save.md has `REFUEL`.
        Order17 = 0x12,
        Reload = 0x13,
        Transfer = 0x14,
        HaltBuilding = 0x15,
        AwaitScaling = 0x16,
        AwaitTapePositioning = 0x17,
        AwaitStealUnit = 0x18,
        AwaitDisableUnit = 0x19,
        Disable = 0x1A,
        MoveToUnit = 0x1B,
        Upgrade = 0x1C,
        LayMine = 0x1D,
        MoveToAttack = 0x1E,
        HaltBuilding2 = 0x1F,
    }
}

/// Alias of the C++ name `UnitOrderType`.
pub type UnitOrderType = UnitOrder;

/// `ORDER_COUNT_MAX` from `enums.hpp`.
pub const ORDER_COUNT_MAX: u8 = UnitOrder::COUNT as u8;

enum_u8! {
    /// Order execution state — C++ `UnitOrderStateType` (47 values).
    UnitOrderState {
        Init = 0x00,
        ExecutingOrder = 0x01,
        ReadyToExecuteOrder = 0x02,
        Store = 0x03,
        PrepareStore = 0x04,
        InProgress = 0x05,
        InTransition = 0x06,
        IssuingPath = 0x07,
        ReadyToFire = 0x08,
        FireInProgress = 0x09,
        State10 = 0x0A,
        BuildInProgress = 0x0B,
        PathRequestCancel = 0x0C,
        BuildCancel = 0x0D,
        Destroy = 0x0E,
        LoadingInProgress = 0x0F,
        FinishLoading = 0x10,
        UnloadingInProgress = 0x11,
        FinishUnloading = 0x12,
        FinishLanding = 0x13,
        FinishTakeOff = 0x14,
        State21 = 0x15,
        ProgressTransforming = 0x16,
        FinishTransforming = 0x17,
        ClearPath = 0x18,
        SelectSite = 0x19,
        BuildClearing = 0x1A,
        Explode = 0x1B,
        MoveInit = 0x1C,
        MoveGettingPath = 0x1D,
        BuildingReady = 0x1E,
        UnitReady = 0x1F,
        Expand = 0x20,
        Shrink = 0x21,
        TapePositioningInit = 0x22,
        TapePositioningEnter = 0x23,
        TapePositioningDeinit = 0x24,
        TapePositioningLeave = 0x25,
        Elevate = 0x26,
        Lower = 0x27,
        AttackPending = 0x28,
        AttackBeginning = 0x29,
        NewOrder = 0x2A,
        Inactive = 0x2B,
        PlacingMines = 0x2C,
        RemovingMines = 0x2D,
        BuildAbort = 0x2E,
    }
}

/// Alias of the C++ name `UnitOrderStateType`.
pub type UnitOrderStateType = UnitOrderState;
