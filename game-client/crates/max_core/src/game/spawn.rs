//! Unit spawn, ids and destruction.
//! Split from `game` under HR-2.2; behaviour-neutral.

use super::*;

impl GameState {
    // -----------------------------------------------------------------------
    // Spawn and destruction (the P3 subset needed by orders)
    // -----------------------------------------------------------------------

    /// Allocates the next `UnitId` (`UnitsManager_DeployUnit`,
    /// `units_manager.cpp:2365`: `id = ++UnitsManager_UnitIdCounter`).
    ///
    /// C++ increments a flat counter that starts at `PLAYER_TEAM_MAX << 13`
    /// after a V70 load ([`Self::load_state`]), so a new id is above every
    /// V70 id (`(team << 13) | object_index`, at most `0x9FFF`). The port
    /// keeps the team encoded in [`UnitId`], so the object index continues
    /// after the highest index already in use. Deriving the index from
    /// `counter & 0x1FFF` is wrong: the loaded counter is `0xA000`, so it
    /// restarts at 1 and collides with the V70 id `(team << 13) | 1`.
    pub(crate) fn allocate_unit_id(&mut self, team: TeamId) -> UnitId {
        let max_index = self
            .units
            .iter()
            .flatten()
            .filter(|unit| !unit.id.is_no_id())
            .map(|unit| unit.id.object_index())
            .max()
            .unwrap_or(0);

        let mut index = max_index.wrapping_add(1) & 0x1FFF;
        // The computed index is free unless the 13-bit space wrapped; then
        // skip live ids instead of reusing one. C++ has the same guard as
        // `SDL_assert(UnitsManager_UnitIdCounter < UnitInfo::NO_ID - 1)`.
        let start = index;
        while self.unit(UnitId::new(team, index)).is_some() {
            index = index.wrapping_add(1) & 0x1FFF;
            assert_ne!(index, start, "unit id object index space is exhausted");
        }

        self.unit_id_counter = self.unit_id_counter.wrapping_add(1);
        UnitId::new(team, index)
    }
    /// Unit spawn — `UnitsManager_DeployUnit` (`units_manager.cpp:2354`) in
    /// the P4 scope: id, name counters, starting orders by type, attributes,
    /// position and list.
    ///
    /// `flags` — extra caller-layer flags; they are merged with the
    /// type flags from `SC_UNITS` ([`crate::access::unit_type_flags`]), as
    /// `UnitsManager_DeployUnit` takes flags from the unit data.
    pub(crate) fn spawn_unit(
        &mut self,
        unit_type: UnitType,
        team: TeamId,
        grid: Point,
        flags: u32,
    ) -> Option<UnitId> {
        let id = self.allocate_unit_id(team);
        let team_index = team.0 as usize;
        let mut unit = UnitInfo::new(unit_type, team, id);
        // C++ `UnitInfo::UnitInfo`: presentation fields (`brightness = 255`,
        // zeros) are created with the unit and live parallel to the slot (F5.3/B).
        let mut presentation = UnitPresentation::new();
        // Type flags — from the `SC_UNITS` table (`Unit::m_flags`); explicit caller
        // flags are merged with them (a P3-compatible input).
        // The C++ code below (`DeployUnit`, `UnitInfo::SetPosition`) reads the already
        // assembled `unit->flags`, so from here on
        // `unit_flags` is used, not just the input `flags`.
        //
        // The team color bits (`HASH_TEAM_*`) are added in C++ by the `UnitInfo`
        // constructor (`unitinfo.cpp:179`). The port does not write them into `flags`: the
        // set of flags enters the canonical state digest, and the reference
        // C++ vector (`tools/sim_vectors`) was built without them. The team color
        // is restored by the same slot→color mapping from `unit.team`
        // (`max_app::overlays::team_color_index`), and if the unit came from a save
        // with the bits already set — they are honoured.
        let merged_flags = flags | crate::access::unit_type_flags(unit_type);
        unit.flags = merged_flags;

        // `UnitInfo::Redraw` (`unitinfo.cpp:1452-1459`) on the first draw: a unit
        // that is born hovering (a V70/`DeployUnit(..., is_existing_unit)` aircraft,
        // or a test/QA spawn with `HOVERING`) gets the air shadow shift, everything
        // else the zero offset. Only the presentation table is touched — the
        // simulation fields (and the snapshot/CRC) do not change.
        presentation.shadow_offset = crate::unit_order::air_shadow_offset(merged_flags);

        // `UnitsManager_DeployUnit` (`units_manager.cpp:2443-2450`): for turrets
        // `UpdateTurretAngle(angle)`, for a spinning turret `image_index_max`
        // is computed from the **turret** frames, not the hull.
        if merged_flags & (unit_flags::TURRET_SPRITE | unit_flags::SPINNING_TURRET) != 0 {
            unit.turret_image_index = unit.turret_image_base.wrapping_add(i16::from(unit.angle));
            if merged_flags & unit_flags::SPINNING_TURRET != 0 {
                let frames = crate::frames::frame_info(unit_type);
                unit.image_index_max = unit.turret_image_base + frames.turret_image_count - 1;
            }
        }

        // `UnitInfo::UnitInfo`: attributes from the team's current values.
        if let Some(values) = self
            .team_units
            .get(team_index)
            .map(|units| *units.current_unit_values(unit_type as u16))
        {
            unit.base_values = values;
        }
        let base = unit.base_values;
        unit.hits = base.get_attribute(ATTRIB_HITS) as u16;
        unit.speed = base.get_attribute(ATTRIB_SPEED) as u16;
        let shots_before = unit.shots;
        unit.shots = base.get_attribute(ATTRIB_ROUNDS) as u8;
        unit.move_and_fire = base.get_attribute(ATTRIB_MOVE_AND_FIRE) as u8;
        unit.ammo = base.get_attribute(ATTRIB_AMMO) as u8;
        unit.storage = base.get_attribute(ATTRIB_STORAGE) as i16;
        unit.engine = 2;
        unit.weapon = if base.get_attribute(ATTRIB_ATTACK) != 0 {
            2
        } else {
            0
        };

        // Owner item 2.1: observation-only trace of the deployment writer.
        crate::shots_trace::trace_shots_write(self, &unit, "spawn::deploy_unit", shots_before);

        // `UnitsManager_DeployUnit` (`units_manager.cpp:2382-2384`): a new
        // unit has empty storage — `if (GameManager_GameState != GAME_STATE_12_DEPLOYING_UNITS
        // && !QuickBuild_MenuActive && !is_existing_unit) unit->storage = 0;`.
        // Previously the port kept `ATTRIB_STORAGE`, and a just-built
        // `ADUMP`/`FDUMP`/`GOLDSM` appeared full — "free" raw material
        // entered the complex pool. During landing (`DeployingUnits`) C++
        // does not zero the storage; concrete cargo is set by
        // `GameManager_ProcessTeamMissionSupplyUnits` (`deploy.rs`).
        if self.game_state != GameStateType::DeployingUnits {
            unit.storage = 0;
        }

        // `UnitInfo::InitStealthStatus` (`unitinfo.cpp:2796`): mines, commandos
        // and submarines are invisible to all; the rest are visible only with
        // `GameManager_AllVisible`, and the own team always sees them. Previously here
        // all ordinary units were marked visible to **all** teams — because of
        // this, foreign bases were visible on the map and minimap without reconnaissance.
        crate::combat::init_stealth_status(&mut unit, self.ai.all_visible);

        // `UnitsManager_DeployUnit` (`units_manager.cpp:2377-2379`): the type
        // name counter in the team — `unit->unit_id = unit_counters[type];
        // ++unit_counters[type]`. The returned number is the low byte of the
        // counter (a `u8` in both engines), so the instance numbers cycle
        // through 256 values; the counter itself stays a `u32` (see
        // [`crate::team::TeamInfo::take_team_unit_counter`]).
        if let Some(team_info) = self.teams.get_mut(team_index) {
            unit.unit_id = team_info.take_team_unit_counter(unit_type as u16);
        }

        if unit_type == UnitType::Infiltrator {
            unit.experience = base.get_attribute(ATTRIB_AGENT_ADJUST) as i16;
        }

        if merged_flags & unit_flags::ANIMATED != 0 {
            // `UnitInfo::UnitInfo` (`unitinfo.cpp:288-294`) reads `image_index`
            // from the type's frame data, and `UnitsManager_DeployUnit`
            // (`units_manager.cpp:2390`) translates `ANIMATED` into
            // `ORDER_EXPLODE/ORDER_STATE_DESTROY`. The flag is taken from the **final**
            // flags: the caller layer (`UnitsManager_StartExplosion`) passes
            // only the class (MOBILE_LAND/…), while `ANIMATED` comes from `SC_UNITS`.
            unit.orders = UnitOrder::Explode;
            unit.state = UnitOrderState::Destroy;
        }

        // Starting orders by type (`UnitsManager_DeployUnit`, switch).
        match unit_type {
            UnitType::SeaTransport
            | UnitType::AirTransport
            | UnitType::ArmouredPersonnelCarrier => {
                unit.storage = 0;
            }
            UnitType::GoldRefinery | UnitType::Habitat | UnitType::MiningStation => {
                unit.orders = UnitOrder::PowerOn;
                unit.state = UnitOrderState::Init;
                unit.prior_orders = UnitOrder::PowerOn;
                unit.prior_state = UnitOrderState::Init;
            }
            UnitType::LandMine
            | UnitType::SeaMine
            | UnitType::GunTurret
            | UnitType::AntiAir
            | UnitType::Artillery
            | UnitType::MissileLauncher
            | UnitType::Radar => {
                unit.orders = UnitOrder::Sentry;
                unit.state = UnitOrderState::ExecutingOrder;
            }
            UnitType::PowerStation | UnitType::PowerGenerator | UnitType::ResearchCentre => {
                unit.orders = UnitOrder::PowerOff;
                unit.state = UnitOrderState::ExecutingOrder;
            }
            UnitType::Barracks | UnitType::Depot | UnitType::Hangar | UnitType::Dock => {
                unit.storage = 0;
            }
            _ => {}
        }

        if team == TeamId::ALIEN && merged_flags & unit_flags::REGENERATING_UNIT != 0 {
            unit.orders = UnitOrder::Disable;
        }

        unit.target_grid = grid;
        unit.grid = grid;
        unit.x = (grid.x as i32 * GFX_MAP_TILE_SIZE + GFX_MAP_TILE_SIZE / 2) as u16;
        unit.y = (grid.y as i32 * GFX_MAP_TILE_SIZE + GFX_MAP_TILE_SIZE / 2) as u16;
        if unit.is_quad() {
            unit.x = unit.x.wrapping_add((GFX_MAP_TILE_SIZE / 2 - 1) as u16);
            unit.y = unit.y.wrapping_add((GFX_MAP_TILE_SIZE / 2 - 1) as u16);
        }

        // `UnitInfo::UnitInfo` (`unitinfo.cpp:316`): a building immediately gets
        // **its own** complex — `AttachComplex(CreateComplex(team))`, and
        // `Complex::Grow` sets `buildings = 1`. Without this the mine had no
        // `unit->GetComplex()`, the `allocate` dialog (`AllocMenu`) did not open,
        // and `Access_UpdateResourcesTotal` did not see the complex mining.
        // Merging with connector neighbors is done by
        // [`crate::complex::update_connectors`] below — like
        // `UnitsManager_UpdateConnectors` after the building scaling
        // completes (`units_manager.cpp:3166`).
        if unit.is_complex_member() {
            unit.complex = self.attach_new_complex(team);
        }

        // Footprint — before moving `unit` into the slot (the 2×2 layout goes to `MapHash`).
        let footprint = unit.footprint();

        // Slot: free (LIFO, like `SmartObjectArray` reuse) or new.
        let slot = match self.free_slots.pop() {
            Some(slot) => {
                self.units[slot as usize] = Some(unit);
                self.presentations[slot as usize] = Some(presentation);
                self.order_data[slot as usize] = OrderData {
                    move_to: grid,
                    fire_on: Point::ZERO,
                };
                if let Some(entry) = self.unit_group.get_mut(slot as usize) {
                    *entry = None;
                }
                slot as usize
            }
            None => {
                self.units.push(Some(unit));
                self.presentations.push(Some(presentation));
                self.order_data.push(OrderData {
                    move_to: grid,
                    fire_on: Point::ZERO,
                });
                self.unit_group.push(None);
                self.units.len() - 1
            }
        };
        // `Hash_UnitHash.PushBack(unit)` — bucket by `id % hash_size`.
        self.unit_hash.push_at(u32::from(id.0), slot as u16);

        // `UnitsManager_DeployUnit` (`units_manager.cpp:2452-2454`): a newly
        // deployed `MININGST` gets `UnitsManager_SetInitialMining` before it is
        // placed on the map (`SetPosition`/hash insert). The call is what gives a
        // mine that is built mid-game — or that joins an existing complex through
        // connectors — its default extraction split: the generator's fuel share
        // first, then raw materials up to the cell maximum, then extra fuel, then
        // gold, all within the 16-unit mining capacity (`units_manager.cpp:1484`).
        // Without it a constructed mine was `POWER_ON` but mined 0/0/0 forever.
        // The landing flow (`deploy.rs`) calls it again; the function is idempotent
        // (C++ calls it from `DeployUnit` there too). The unit-id hash is already
        // populated, so `unit_mut(id)` finds the fresh slot.
        if unit_type == UnitType::MiningStation {
            crate::deploy::set_initial_mining(self, id, grid);
        }

        // `Hash_MapHash.Add` (`units_manager.cpp`): the cell (for 2×2 structures —
        // three more cells).
        self.map_hash
            .add(id, grid.x as u16, grid.y as u16, footprint, false);

        self.add_to_draw_list(id);

        // `Access_UpdateMapStatus(unit, true)` — scan coverage (P6).
        self.update_map_status(id, true);

        // `UnitsManager_UpdateConnectors(unit)` (`units_manager.cpp:2051`):
        // the building searches neighbors in eight directions, merges complexes
        // (`AttachToPrimaryComplex`) and recomputes stocks. In C++ the call happens
        // after `ORDER_AWAIT_SCALING`/`EXPAND` completes; in the port the building already stands
        // on the map, so connectors are computed immediately — otherwise the factory would not see
        // the complex materials until the end of the animation. A building in `ORDER_IDLE`
        // (ready but not yet unfolded) does not join the complex: its order
        // is restored by `UnitsManager_BuildingReady`, and then `update_connectors`
        // is called from `process_order_await_scaling`.
        if self
            .unit(id)
            .is_some_and(|unit| unit.is_complex_member() && unit.orders != UnitOrder::Idle)
        {
            crate::complex::update_connectors(self, id);
        }

        Some(id)
    }
    /// `UnitInfo::AttachComplex` (`unitinfo.cpp:1978`) in the model scope:
    /// a new team complex (`TeamUnits::CreateComplex`) + `Complex::Grow`.
    ///
    /// Returns the complex id; `None` if the team has no slot.
    pub(crate) fn attach_new_complex(&mut self, team: TeamId) -> Option<crate::team::ComplexId> {
        let team_units = self.team_units.get_mut(team.0 as usize)?;
        let id = team_units.create_complex();
        let complex = team_units.get_complex_mut(id)?;
        complex.grow();
        Some(id)
    }
    /// `UnitsManager_RemoveConnections` (`units_manager.cpp:1556`) in the
    /// model scope: clearing paired bits on neighbors and splitting the complex
    /// (`UnitInfo::DetachComplex`).
    ///
    /// C++ calls `RemoveConnections` from `UnitsManager_BuildClearing` before
    /// `DestroyUnit`; in the port destruction goes through [`Self::destroy_unit`],
    /// so the complex split is done here too.
    pub(crate) fn remove_connections(&mut self, id: UnitId) {
        crate::complex::remove_connections(self, id);
    }
    /// Unit destruction — a subset of `UnitsManager_DestroyUnit`
    /// (`units_manager.cpp`) sufficient for the P4 loop: removal from lists,
    /// hashes, attacks and events, scan coverage and AI tasks.
    ///
    /// TODO(P3): complexes, cargo, trails/rubble, loss statistics.
    pub(crate) fn destroy_unit(&mut self, id: UnitId) {
        let Some(slot) = self.lookup(id) else {
            return;
        };
        let placement = self.unit(id).map(|unit| (unit.grid, unit.footprint()));
        // End the attack before removing from the hash (`UnitsManager_EndAttack` finds
        // the unit by id).
        self.end_attack(id);

        // `Access_UpdateMapStatus(unit, false)` and `Ai_RemoveUnit` (P6).
        self.update_map_status(id, false);
        crate::ai::ai_remove_unit(self, id);

        // `UnitsManager_RemoveConnections` → `DetachComplex` (`units_manager.cpp:1569`):
        // the building leaves the complex, the remaining connected groups get their
        // own complexes, connector bits are cleared on neighbors.
        if let Some(unit) = self.unit(id) {
            if unit.is_complex_member() {
                self.remove_connections(id);
            }
        }

        self.clear_group_member(id);
        self.remove_unit_from_unit_lists(id);
        self.unit_hash.remove_at(u32::from(id.0), &(slot as u16));
        if let Some((grid, footprint)) = placement {
            self.map_hash
                .remove(id, grid.x as u16, grid.y as u16, footprint);
        }
        if let Some(entry) = self.units.get_mut(slot) {
            *entry = None;
        }
        if let Some(entry) = self.presentations.get_mut(slot) {
            *entry = None;
        }
        if let Some(entry) = self.unit_group.get_mut(slot) {
            *entry = None;
        }
        self.free_slots.push(slot as u16);
        self.pending_attacks.retain(|unit| *unit != id);
        self.pending_air_group_leader = self.pending_air_group_leader.filter(|unit| *unit != id);
        self.unit_events.retain(|event| event.unit() != id);
        self.path_requests.retain(|request| request.unit != id);
        for targets in &mut self.delayed_attack_targets {
            targets.retain(|unit| *unit != id);
        }
        for active in &mut self.units_active {
            if *active == Some(id) {
                *active = None;
            }
        }
    }
}
