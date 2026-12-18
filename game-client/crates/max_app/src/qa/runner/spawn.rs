//! Unit command execution: spawn, transfer, credits and allocation.
//!
//! Split from `qa::runner` under HR-2.2; behaviour-neutral.

use super::*;

use max_core::classification::UnitTypeClassify;

impl QaRunner {
    pub(crate) fn execute(&mut self, command: &Command) -> Result<Flow, String> {
        // `main.rs` passes `settings["disable_fx"]`/volume to the audio layer every
        // frame; the QA driver does the same before each command so that
        // `assert prefs-audio` sees the effect of `prefs toggle disable_fx`.
        self.sync_audio();

        match command {
            Command::Click(x, y) => self.send(InputEvent::MouseClick(*x, *y)),
            Command::ClickUnit(name) => self.click_unit(name),
            Command::ClickEnemy {
                name,
                team,
                near_viewport,
            } => self.click_enemy(name, *team, *near_viewport),
            Command::RightClick(x, y) => self.send(InputEvent::RightClick(*x, *y)),
            Command::Key(key) => self.send(InputEvent::Key(*key)),
            Command::Type(text) => {
                for character in text.chars() {
                    self.send(InputEvent::Key(Key::Char(character)))?;
                }
                self.detail = Some(format!("{text:?}"));
                Ok(Flow::Continue)
            }
            Command::Wait(frames) => self.wait(*frames as usize),
            Command::WaitFiring => self.wait_firing(),
            Command::Tick(frames) => {
                for _ in 0..*frames {
                    self.frame()?;
                }
                self.detail = Some(format!("{frames} кадров"));
                Ok(Flow::Continue)
            }
            Command::Mem => self.mem(),
            Command::Anim(millis) => self.anim(*millis),
            Command::Shot(name) => self.shot(name),
            Command::Assert(assertion) => self.check(assertion.clone()),
            Command::Save(name) => self.save(name),
            Command::SaveV70(name) => self.save_v70(name),
            Command::SaveV70Recipe(name) => self.save_v70_recipe(name),
            Command::Load(name) => self.load(name),
            Command::Exit => Ok(Flow::Exit),
            Command::Menu(target) => self.menu(*target),
            Command::Setup(action) => self.setup(*action),
            Command::Players { slot, kind } => self.players(*slot, *kind),
            Command::BuiltinAi { slot } => self.builtin_ai(*slot),
            Command::AiOnly(enabled) => self.ai_only(*enabled),
            Command::AiRounds(rounds) => self.ai_rounds(*rounds),
            Command::Snapshot(name) => self.snapshot(name),
            Command::AiReport => self.ai_report(),
            Command::Select(x, y) => self.select_point(*x, *y),
            Command::SelectUnit(index) => self.select_unit(*index),
            Command::SelectLast => self.select_last(),
            Command::SelectType(name) => self.select_type(name),
            Command::Move(x, y) => self.move_point(*x, *y, &format!("move {x} {y}")),
            Command::MoveGrid(x, y) => self.move_grid(*x, *y),
            Command::MoveNear => self.move_near(),
            Command::MoveNearRefused => self.move_near_refused(),
            Command::HoverGrid(x, y) => self.hover_grid(*x, *y),
            Command::HoverCenter => self.hover_center(),
            Command::Center(target) => self.center(*target),
            Command::Burst { name, frames } => self.burst(name.as_deref(), *frames),
            Command::NoFow(enabled) => self.no_fow(*enabled),
            Command::Launch(action) => self.launch(*action),
            Command::EndTurn => self.end_turn(),
            Command::Mobilize(action) => self.mobilize(*action),
            Command::Landing(action) => self.landing(*action),
            Command::Build(action) => self.build(*action),
            Command::Upgrade(action) => self.upgrade(*action),
            Command::Research(action) => self.research(*action),
            Command::Help(action) => self.help(action.clone()),
            Command::UnitMenu(action) => self.unit_menu(action.clone()),
            Command::Allocate(action) => self.allocate(*action),
            Command::Transfer(action) => self.transfer(*action),
            Command::Prefs(action) => self.prefs(action.clone()),
            Command::Spawn { enemy, name } => self.spawn(*enemy, name),
            Command::SpawnAt { x, y, name } => self.spawn_at(*x, *y, name),
            Command::SelfDestruct(action) => self.self_destruct_command(*action),
            Command::ComplexRaw(value) => self.complex_transfer(Some(*value), None, None),
            Command::ComplexFuel(value) => self.complex_transfer(None, Some(*value), None),
            Command::ComplexGold(value) => self.complex_transfer(None, None, Some(*value)),
            Command::TeamValues {
                name,
                attribute,
                value,
            } => self.team_values(name, attribute, *value),
            Command::Credits(value) => self.set_credits(*value),
            Command::MultiplayerSetup => self.multiplayer_setup(),
            Command::Desync(action) => self.desync(*action),
            Command::ChatWindow(action) => self.chat_window(*action),
        }
    }
    /// `spawn [enemy] NAME` — QA-only: place a unit on a free cell.
    ///
    /// Needed for menu items unavailable in mobilization (commando,
    /// transport, bulldozer, rubble, a building for `remove`): the script places
    /// the unit next to the selected one or in the map center without touching the match otherwise.
    pub(crate) fn spawn(&mut self, enemy: bool, name: &str) -> Result<Flow, String> {
        let wanted = name.trim().to_ascii_lowercase();
        let unit_type = max_core::UnitType::ALL
            .iter()
            .copied()
            .find(|unit_type| {
                crate::buildmenu::unit_name(*unit_type).to_ascii_lowercase() == wanted
                    || format!("{unit_type:?}").to_ascii_lowercase() == wanted
            })
            .ok_or_else(|| format!("spawn: неизвестный тип юнита «{name}»"))?;

        let player = self.app.player_team();
        let team = if enemy {
            (0u8..4)
                .map(max_core::team::TeamId)
                .find(|team| *team != player)
                .unwrap_or(max_core::team::TeamId::GREEN)
        } else {
            player
        };

        let anchor = self
            .app
            .hud()
            .selected
            .and_then(|id| self.app.state_ref().unit(id))
            .map(|unit| unit.grid)
            .unwrap_or_else(|| {
                max_core::geo::Point::new(
                    self.app.state_ref().map().size.width / 2,
                    self.app.state_ref().map().size.height / 2,
                )
            });

        let size = max_core::production::footprint(unit_type);
        let cell = (0..=8)
            .flat_map(|radius| {
                let mut cells = Vec::new();
                for dy in -radius..=radius {
                    for dx in -radius..=radius {
                        cells.push(max_core::geo::Point::new(anchor.x + dx, anchor.y + dy));
                    }
                }
                cells
            })
            .find(|cell| {
                (!requires_placement_surface(unit_type)
                    || self.app.state_ref().site_surface_allowed(unit_type, *cell))
                    && (0..size).all(|dy| {
                        (0..size).all(|dx| {
                            let point = max_core::geo::Point::new(cell.x + dx, cell.y + dy);
                            self.app.state_ref().map().index(point.x, point.y).is_some()
                                && self.app.state_ref().units_at(point).is_empty()
                        })
                    })
            })
            .ok_or_else(|| format!("spawn {name}: нет свободной клетки рядом с {anchor:?}"))?;

        let flags = max_core::access::unit_type_flags(unit_type);
        let id = self
            .app
            .universe
            .spawn_unit(unit_type, team, cell, flags)
            .ok_or_else(|| format!("spawn {name}: не удалось поставить юнита"))?;

        if let Some(unit) = self.app.universe.unit_mut(id) {
            unit.set_visible_to_team(player, true);
        }

        if enemy {
            // A unit deployed outside `GAME_STATE_12_DEPLOYING_UNITS` keeps the
            // constructor's `ORDER_IDLE` (`UnitsManager_DeployUnit`,
            // `units_manager.cpp:2354-2440`). The oracle's pursue check refuses
            // an idle target (`enemy->GetOrder() != ORDER_IDLE`,
            // `units_manager.cpp:3516-3603`), so an attack order on a QA-spawned
            // enemy would be dropped before the fire branch. `AWAIT` is a
            // stationary non-idle order: the target is valid, but it does not
            // react or take AI tasks during the scenario.
            self.app.universe.set_order(
                id,
                max_core::enums::UnitOrder::Await,
                max_core::enums::UnitOrderState::ExecutingOrder,
            );
        }

        self.detail = Some(format!(
            "{} {} в ({}, {})",
            if enemy {
                "вражеский"
            } else {
                "свой"
            },
            crate::buildmenu::unit_name(unit_type),
            cell.x,
            cell.y
        ));

        Ok(Flow::Continue)
    }
    /// `spawn at X Y NAME` — QA-only: a unit **in the specified cell**.
    ///
    /// Needed to check complex merging by connectors (e.g. place
    /// `ADUMP` right next to a mine): `spawn NAME` searches for a free cell itself and may
    /// place a storage diagonally, where there is no link.
    pub(crate) fn spawn_at(&mut self, x: i16, y: i16, name: &str) -> Result<Flow, String> {
        // `spawn at X Y enemy NAME` — a foreign unit (for scenarios with known
        // geometry: a diagonal shot, a complex, etc.).
        let (enemy, name) = match name.trim().strip_prefix("enemy ") {
            Some(name) => (true, name.trim()),
            None => (false, name.trim()),
        };
        let wanted = name.to_ascii_lowercase();
        let unit_type = max_core::UnitType::ALL
            .iter()
            .copied()
            .find(|unit_type| {
                crate::buildmenu::unit_name(*unit_type).to_ascii_lowercase() == wanted
                    || format!("{unit_type:?}").to_ascii_lowercase() == wanted
            })
            .ok_or_else(|| format!("spawn at: неизвестный тип юнита «{name}»"))?;

        let player = self.app.player_team();
        let team = if enemy {
            max_core::TeamId((player.0 + 1) % 2)
        } else {
            player
        };
        let cell = Point::new(x, y);
        let size = max_core::production::footprint(unit_type);
        let surface_gated = requires_placement_surface(unit_type);
        let land_type = max_core::access::unit_type_land_type(unit_type);

        for dy in 0..size {
            for dx in 0..size {
                let point = Point::new(cell.x + dx, cell.y + dy);

                if self.app.state_ref().map().index(point.x, point.y).is_none() {
                    return Err(format!(
                        "spawn at: клетка ({}, {}) вне карты",
                        point.x, point.y
                    ));
                }
                if surface_gated && !self.app.state_ref().site_surface_allowed(unit_type, cell) {
                    return Err(format!(
                        "spawn at: клетка ({}, {}) не подходит по поверхности для {}",
                        point.x,
                        point.y,
                        crate::buildmenu::unit_name(unit_type)
                    ));
                }
                // An own WaterPlatform cell is a build surface for a non-water-only
                // placement (`Access_GetModifiedSurfaceType` +
                // `TaskManageBuildings::ClearPlannedBuildings`): the QA spawn mirrors
                // the engine's `site_is_free_except` and lets the building stand over
                // the platform.
                let occupied = self.app.state_ref().units_at(point).iter().any(|id| {
                    let Some(other) = self.app.state_ref().unit(*id) else {
                        return false;
                    };

                    !(surface_gated
                        && other.unit_type == max_core::UnitType::WaterPlatform
                        && other.team == team
                        && land_type != max_core::access::SURFACE_TYPE_WATER)
                });
                if occupied {
                    return Err(format!(
                        "spawn at: клетка ({}, {}) занята",
                        point.x, point.y
                    ));
                }
            }
        }

        let flags = max_core::access::unit_type_flags(unit_type);
        let id = self
            .app
            .universe
            .spawn_unit(unit_type, team, cell, flags)
            .ok_or_else(|| format!("spawn at: не удалось поставить юнита {name}"))?;

        if let Some(unit) = self.app.universe.unit_mut(id) {
            unit.set_visible_to_team(player, true);
        }

        if enemy || unit_type == max_core::UnitType::Connector {
            // See `spawn`: `AWAIT` makes the QA-spawned target valid for the
            // oracle's pursue check (`units_manager.cpp:3516-3603`) without
            // letting it react or take AI tasks during the scenario. A QA-spawned
            // connector needs the order a completed one keeps
            // (`UnitInfo::SpawnNewUnit`, `unitinfo.cpp:3552-3582`): otherwise it
            // stays `ORDER_IDLE` and neither the pipeline mask nor its frames are
            // drawn, so the `pipeline.qa` golden cannot see the chain.
            self.app.universe.set_order(
                id,
                max_core::enums::UnitOrder::Await,
                max_core::enums::UnitOrderState::ExecutingOrder,
            );
        }

        self.detail = Some(format!(
            "{} в ({}, {})",
            crate::buildmenu::unit_name(unit_type),
            cell.x,
            cell.y
        ));

        Ok(Flow::Continue)
    }
    /// `selfdestruct arm|ok|cancel|advance N` — the `SelfDestructMenu` dialog.
    pub(crate) fn self_destruct_command(
        &mut self,
        action: crate::qa::script::SelfDestructCommand,
    ) -> Result<Flow, String> {
        use crate::qa::script::SelfDestructCommand;

        if self.app.self_destruct().is_none() {
            return Err("selfdestruct: диалог не открыт".to_string());
        }

        let detail = match action {
            SelfDestructCommand::Arm => {
                let action = self.app.self_destruct_input(InputEvent::Key(Key::Enter));
                format!("arm: {action:?}")
            }
            SelfDestructCommand::Ok => {
                let armed = self.app.self_destruct().is_some_and(|menu| menu.is_armed());

                if !armed {
                    return Err("selfdestruct ok: анимация ещё не доиграла (advance N)".to_string());
                }

                let rect = self
                    .app
                    .self_destruct()
                    .map(|menu| menu.ok_rect())
                    .expect("диалог открыт");
                let action = self.app.self_destruct_input(InputEvent::MouseClick(
                    rect.ulx + rect.width / 2,
                    rect.uly + rect.height / 2,
                ));

                // The `ORDER_EXPLODE` order lies in the queue (`HudState::pending`):
                // the offline path applies it in `App::flush_orders`, like `ui.rs`
                // (`apply_pending_orders`) after a menu item.
                self.app.flush_orders();

                format!("ok: {action:?}")
            }
            SelfDestructCommand::Cancel => {
                let action = self.app.self_destruct_input(InputEvent::Key(Key::Escape));
                format!("cancel: {action:?}")
            }
            SelfDestructCommand::Advance(millis) => {
                let total = f64::from(millis) / 1000.0;
                let step = 1.0f64 / 60.0;
                let mut elapsed = 0.0f64;

                while elapsed + f64::EPSILON < total {
                    let dt = step.min(total - elapsed).max(f64::EPSILON) as f32;
                    self.app.advance_self_destruct(dt);
                    elapsed += f64::from(dt);
                }

                let frame = self.app.self_destruct().map(|menu| menu.frame).unwrap_or(0);
                format!("advance {millis} мс: кадр {frame}")
            }
        };

        self.detail = Some(detail);

        Ok(Flow::Continue)
    }
    /// `complex raw N` — QA-only: raw material stock of the selected unit's complex.
    ///
    /// Like `Complex::Transfer(raw, 0, 0)` (`complex.cpp:178`): changes the complex
    /// cache **and spreads** the difference over the members' storages in the order
    /// `UnitsManager_StationaryUnits`. This matters for production: a factory
    /// spends the `storage` of connected storages
    /// (`production::complex_raw_materials`), not the cache field.
    /// `complex raw|fuel|gold N` — QA-only `Complex::Transfer(raw, fuel, gold)`
    /// for the complex of the selected unit (or the first team complex).
    pub(crate) fn complex_transfer(
        &mut self,
        raw: Option<i32>,
        fuel: Option<i32>,
        gold: Option<i32>,
    ) -> Result<Flow, String> {
        let team = self.app.player_team();
        let complex = self
            .app
            .selected_complex()
            .map(|id| max_core::team::ComplexId(id as i16))
            .or_else(|| {
                self.app
                    .state_ref()
                    .team_units()
                    .get(team.0 as usize)
                    .and_then(|units| {
                        units
                            .complexes()
                            .first()
                            .map(|complex| complex.complex_id())
                    })
            })
            .ok_or_else(|| "complex: у команды нет комплекса".to_string())?;

        let Some(target) = self.app.state_ref().complex(team, complex.0 as u16) else {
            return Err("complex: комплекс не найден".to_string());
        };

        // Absolute values, like the former `complex raw N`: we compute the delta
        // to the current field and call `Complex::Transfer`. Unspecified resources are not
        // touched.
        let delta_raw = raw.map_or(0, |value| value - i32::from(target.raw));
        let delta_fuel = fuel.map_or(0, |value| value - i32::from(target.fuel));
        let delta_gold = gold.map_or(0, |value| value - i32::from(target.gold));
        let detail = format!(
            "complex raw={} fuel={} gold={}",
            raw.map_or_else(|| i32::from(target.raw).to_string(), |v| v.to_string()),
            fuel.map_or_else(|| i32::from(target.fuel).to_string(), |v| v.to_string()),
            gold.map_or_else(|| i32::from(target.gold).to_string(), |v| v.to_string()),
        );

        self.app
            .universe
            .complex_transfer(team, complex, delta_raw, delta_fuel, delta_gold);

        self.detail = Some(detail);

        Ok(Flow::Continue)
    }
    /// `teamvalues NAME ATTR VALUE` — QA-only: the current value of a team attribute.
    pub(crate) fn team_values(
        &mut self,
        name: &str,
        attribute: &str,
        value: i32,
    ) -> Result<Flow, String> {
        let wanted = name.trim().to_ascii_lowercase();
        let unit_type = max_core::UnitType::ALL
            .iter()
            .copied()
            .find(|unit_type| {
                crate::buildmenu::unit_name(*unit_type).to_ascii_lowercase() == wanted
                    || format!("{unit_type:?}").to_ascii_lowercase() == wanted
            })
            .ok_or_else(|| format!("teamvalues: неизвестный тип «{name}»"))?;

        use max_core::unit_values::*;
        let attribute = match attribute {
            "turns" => ATTRIB_TURNS,
            "hits" => ATTRIB_HITS,
            "armor" => ATTRIB_ARMOR,
            "attack" => ATTRIB_ATTACK,
            "speed" => ATTRIB_SPEED,
            "range" => ATTRIB_RANGE,
            "rounds" => ATTRIB_ROUNDS,
            "scan" => ATTRIB_SCAN,
            "ammo" => ATTRIB_AMMO,
            "storage" => ATTRIB_STORAGE,
            other => {
                return Err(format!(
                    "teamvalues: неизвестный атрибут «{other}» (turns|hits|armor|attack|speed|range|rounds|scan|ammo|storage)"
                ))
            }
        };

        let team = self.app.player_team();
        let Some(units) = self.app.universe.team_units_mut(team) else {
            return Err("teamvalues: у команды нет TeamUnits".to_string());
        };
        units
            .current_unit_values_mut(unit_type as u16)
            .set_attribute(attribute, value);

        self.detail = Some(format!(
            "{:?} {} = {value}",
            unit_type,
            crate::mobilize::attribute_name(attribute)
        ));

        Ok(Flow::Continue)
    }
    /// `credits N` — QA-only: sets the local team treasury (`TeamUnits::gold`).
    ///
    /// The starting deposit burns at landing, so a scenario that exercises an
    /// in-game gold-spending menu grants the gold here, standing in for income
    /// earned in the match (a gold refinery).
    pub(crate) fn set_credits(&mut self, value: u32) -> Result<Flow, String> {
        let team = self.app.player_team();
        let Some(units) = self.app.universe.team_units_mut(team) else {
            return Err("credits: у команды нет TeamUnits".to_string());
        };
        units.set_gold(value);

        self.detail = Some(format!("credits = {value}"));

        Ok(Flow::Continue)
    }
    /// `allocate …` — the mine extraction allocation dialog (C++ `AllocMenu`,
    /// the `ALLOCFRM` window).
    pub(crate) fn allocate(
        &mut self,
        action: crate::qa::script::AllocateCommand,
    ) -> Result<Flow, String> {
        use crate::qa::script::AllocateCommand;

        let app = &mut self.app;

        let detail = match action {
            AllocateCommand::Open => {
                // The dialog opens the same way as for the player
                // (`App::open_alloc_menu` — the `allocate` item handler).
                if app.open_alloc_menu() {
                    let (complex, free) = app
                        .alloc_menu()
                        .map(|menu| (menu.complex.0, menu.free_capacity()))
                        .unwrap_or((0, 0));

                    format!("меню открыто (комплекс {complex}, свободно {free})")
                } else {
                    return Err(
                        "allocate open: нужна выделенная включённая шахта (select type MiningStation)"
                            .to_string(),
                    );
                }
            }
            AllocateCommand::Select(kind) => {
                let Some(menu) = app.alloc_menu_mut() else {
                    return Err("allocate select: меню не открыто".to_string());
                };
                menu.selected = kind;
                format!("выбран ресурс {}", kind.name())
            }
            AllocateCommand::Set { kind, level } => {
                let Some(menu) = app.alloc_menu() else {
                    return Err("allocate set: меню не открыто".to_string());
                };
                let kind = kind.unwrap_or(menu.selected);
                app.alloc_menu_set(kind, level);
                let Some(menu) = app.alloc_menu() else {
                    return Err("allocate set: меню закрылось".to_string());
                };
                format!(
                    "{} = {} (свободно {})",
                    kind.name(),
                    menu.production_of(kind),
                    menu.free_capacity()
                )
            }
            AllocateCommand::Adjust { kind, increase } => {
                let Some(menu) = app.alloc_menu() else {
                    return Err("allocate row: меню не открыто".to_string());
                };
                let kind = kind.unwrap_or(menu.selected);
                app.alloc_menu_adjust(kind, increase);
                let Some(menu) = app.alloc_menu() else {
                    return Err("allocate row: меню закрылось".to_string());
                };
                format!(
                    "{} {}= {} (свободно {})",
                    kind.name(),
                    if increase { "+1" } else { "-1" },
                    menu.production_of(kind),
                    menu.free_capacity()
                )
            }
            AllocateCommand::Done | AllocateCommand::Cancel => {
                if app.alloc_menu().is_none() {
                    return Err("allocate done: меню не открыто".to_string());
                }
                // `Remote_SendNetPacket_11`: `ORDER_NEW_ALLOCATE` (08/P5) to
                // each mine of the complex, then closing.
                let queued = app.queue_alloc_orders();
                app.flush_orders();
                let line = app
                    .close_alloc_menu()
                    .unwrap_or_else(|| "меню закрыто".to_string());
                format!("{line}; приказов 08/P5: {queued}")
            }
        };

        self.detail = Some(detail);

        Ok(Flow::Continue)
    }
    /// `settings["disable_fx"]`/`fx_sound_level` → `AudioPlayer`.
    pub(crate) fn sync_audio(&mut self) {
        self.ctx.audio.set_enabled(self.app.sound_enabled());
        self.ctx
            .audio
            .set_volume(self.app.preferences().sound_volume());
    }
}

/// Whether the QA placement commands validate the footprint surface for `unit_type`.
///
/// The terrain invariant is about placement of stationary objects (buildings, turrets,
/// connectors): a ground building may not stand on water or coast. Mobile units are not
/// placed structures; the QA fixtures may still spawn them on any cell.
fn requires_placement_surface(unit_type: max_core::enums::UnitType) -> bool {
    unit_type.is_building() || unit_type.is_stationary()
}
