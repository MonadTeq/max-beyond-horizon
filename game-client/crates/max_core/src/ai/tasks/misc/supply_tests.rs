//! `TaskGetMaterials::DoTransfer` — the fetch reads the complex **storage pool**.
//!
//! Oracle: `taskgetmaterials.cpp:130-158`. A stationary source pays from
//! `source->GetComplex()->GetCargoInfo(materials, capacity)` — the summed
//! `storage` of every complex member (`complex.cpp:136-147`, `cargo.cpp:30-68`) —
//! and caps the transfer at `materials.raw`. The `Access_UpdateResourcesTotal`
//! cache (`complex.raw`) is **not** the storage: it also carries the current
//! turn's mining production, so a fetch that read the cache could promise
//! material no member storage physically holds, and the truck would wait for a
//! transfer that never happens.

use super::*;
use crate::enums::TeamClan;
use crate::game::GameState;
use crate::team::TeamId;
use crate::TeamUnits;

fn state() -> GameState {
    let mut state = GameState::new();
    state.teams[0].team_type = crate::team::TeamKind::Player;
    state.team_units[0] = TeamUnits::with_clan(TeamClan::Random);
    state
}

fn spawn(state: &mut GameState, unit_type: UnitType, grid: Point) -> UnitId {
    state
        .spawn_unit(unit_type, TeamId::RED, grid, 0)
        .expect("unit")
}

/// A complex whose **storage** sum is 40 raw while its `Access_UpdateResourcesTotal`
/// cache reads 100 (40 stored + 60 mined this turn):
///
/// ```text
///   ADUMP(10,10, empty) -- ADUMP(11,10, 40 raw) -- MINE(12,10, 60 raw/turn)
/// ```
///
/// The requestor (a supply truck) stands next to the empty dump, so the source of
/// the fetch is the empty dump — the material for it can only come from the pool.
fn pool_state() -> (GameState, UnitId, UnitId) {
    let mut state = state();
    // A ready building joins the connector graph (`team_building_at` skips
    // `ORDER_IDLE`, which the port uses for a not-yet-unfolded building), so the
    // fixture gives the dumps the `ORDER_AWAIT` of a completed building.
    // A `MaterialStorage` is `STATIONARY | STANDALONE` and 1×1 (`Footprint` = the
    // `BUILDING` flag), so the cells must touch.
    let empty = spawn(&mut state, UnitType::MaterialStorage, Point::new(10, 10));
    state.unit_mut(empty).expect("dump").orders = UnitOrder::Await;
    let full = spawn(&mut state, UnitType::MaterialStorage, Point::new(11, 10));
    state.unit_mut(full).expect("dump").orders = UnitOrder::Await;
    let mine = spawn(&mut state, UnitType::MiningStation, Point::new(12, 10));
    let requestor = spawn(&mut state, UnitType::SupplyTruck, Point::new(9, 10));

    // `UnitsManager_UpdateConnectors` once the buildings are ready
    // (`units_manager.cpp:3166`): `spawn_unit` skips it for a not-yet-unfolded
    // building (`ORDER_IDLE`), and the fixture has no construction to finish.
    for id in [full, mine] {
        crate::complex::update_connectors(&mut state, id);
    }

    state.unit_mut(full).expect("full dump").storage = 40;
    {
        let unit = state.unit_mut(mine).expect("mine");
        unit.orders = UnitOrder::PowerOn;
        unit.state = UnitOrderState::ExecutingOrder;
        unit.raw_mining = 60;
        unit.total_mining = 60;
    }

    let complex = state.unit(empty).expect("dump").complex.expect("complex");
    for id in [full, mine] {
        assert_eq!(
            state.unit(id).expect("member").complex,
            Some(complex),
            "the graph is one connected complex"
        );
    }

    crate::alloc::update_resources_total(&mut state, TeamId::RED, complex);

    // The cache counts the mining production; the storage pool does not.
    assert_eq!(
        state
            .complex(TeamId::RED, complex.0 as u16)
            .expect("complex")
            .raw,
        100,
        "Access_UpdateResourcesTotal = 40 stored + 60 mined"
    );
    assert_eq!(
        crate::alloc::get_cargo_info(&state, TeamId::RED, complex)
            .0
            .raw,
        40,
        "Complex::GetCargoInfo = the storage sum only"
    );

    (state, empty, requestor)
}

/// The fetch of the empty dump is capped by the **pool** storage, not by the
/// cache that counts this turn's mining. The oracle's `if (transfer_cargo >
/// materials.raw) transfer_cargo = materials.raw` (`taskgetmaterials.cpp:148-150`)
/// therefore never orders more than the complex can hand over.
#[test]
fn the_fetch_is_capped_by_the_complex_storage_not_the_cache() {
    let (mut state, source, requestor) = pool_state();

    state.with_task_manager(|task_manager, world| {
        let mut ctx = TaskCtx::new(task_manager, world);
        do_transfer(&mut ctx, source, requestor, 1_000);
    });

    let unit = state.unit(source).expect("source");
    assert_eq!(
        unit.transfer_cargo, 40,
        "the transfer is capped by the 40 raw of the storage pool"
    );
    assert_eq!(unit.parent_unit, Some(requestor));
    assert_eq!(unit.orders, UnitOrder::Transfer);
}

/// A complex with mining but no stored material yields no fetch at all: the
/// cache alone must not start a transfer.
#[test]
fn mined_material_does_not_start_a_transfer_while_the_storages_are_empty() {
    let (mut state, empty, requestor) = pool_state();
    let complex = state.unit(empty).expect("dump").complex.expect("complex");

    // Drain the only storage: the mining still fills the cache.
    for id in state.unit_list(UnitListKind::Stationary).to_vec() {
        if let Some(unit) = state.unit_mut(id) {
            if unit.complex == Some(complex) {
                unit.storage = 0;
            }
        }
    }
    crate::alloc::update_resources_total(&mut state, TeamId::RED, complex);
    assert!(
        state
            .complex(TeamId::RED, complex.0 as u16)
            .expect("complex")
            .raw
            > 0,
        "the cache still shows this turn's mining"
    );

    state.with_task_manager(|task_manager, world| {
        let mut ctx = TaskCtx::new(task_manager, world);
        do_transfer(&mut ctx, empty, requestor, 1_000);
    });

    assert_eq!(
        state.unit(empty).expect("source").transfer_cargo,
        0,
        "nothing is stored — nothing can be fetched"
    );
    assert_ne!(
        state.unit(empty).expect("source").orders,
        UnitOrder::Transfer,
        "no transfer order is issued"
    );
}
