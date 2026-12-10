use super::*;

#[test]
fn default_config_points_at_the_repository_layout() {
    let config = AppConfig::default();

    assert_eq!(config.mode, AppMode::Demo);
    assert_eq!(config.demo_turns, 5);
    assert_eq!(config.horizon_port, 8082);
    assert_eq!(
        config.max_res,
        PathBuf::from("origins/max-original/MAX.RES")
    );
    assert_eq!(config.save, None);
}

#[test]
fn p2_reference_matches_the_vector_case() {
    let config = NewGameConfig::p2_reference();

    assert_eq!(config.planet, Planet::Snowcrab);
    assert_eq!(config.seed, 0);
    assert_eq!(config.raw.value(), 1);
    assert_eq!(config.fuel.value(), 1);
    assert_eq!(config.gold.value(), 1);
    assert_eq!(config.derelicts.value(), 0);
    assert_eq!(
        config.teams,
        vec![
            TeamStart::new(TeamId::RED, Point::new(20, 20)),
            TeamStart::new(TeamId::BLUE, Point::new(70, 70)),
        ]
    );
}

#[test]
fn digest_line_has_the_documented_fields() {
    let digest = AppDigest::capture(GameUniverse::default().snapshot(), 0);
    let line = digest.to_line();

    assert!(line.contains("ticks=0"));
    assert!(line.contains("state_digest=0x"));
    assert!(line.contains("replay_crc=0x"));
    assert_eq!(
        digest,
        AppDigest::capture(GameUniverse::default().snapshot(), 0)
    );
}

/// Unique temporary test directory (without external crates).
fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "max_app_{tag}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

#[test]
fn displayed_speed_follows_the_visual_route_not_the_tick() {
    // The panel's `Speed` row must fall with the sprite (`Paths_CalculateStep`
    // decrements the value as C++ walks a cell). The port's simulation paces the
    // route itself (`max_core::MOVEMENT_CELLS_PER_SECOND`) and the frame draws the
    // sprite on the simulation cell, so the panel reads exactly the simulation speed.
    let mut app = App::new(AppConfig::default());
    let mut setup = LocalSetup::default();
    setup.world = 0;
    setup.timer = 0;
    setup.team_types = [
        max_core::team::TeamKind::Player,
        max_core::team::TeamKind::Computer,
        max_core::team::TeamKind::None,
        max_core::team::TeamKind::None,
    ];
    if app.start_local_game(&setup).is_err() {
        eprintln!("displayed_speed: no map data");
        return;
    }

    let team = app.player_team();
    let surveyor = app
        .state_ref()
        .unit_ids_in_order()
        .into_iter()
        .find(|id| {
            app.state_ref().unit(*id).is_some_and(|unit| {
                unit.team == team && unit.unit_type == max_core::enums::UnitType::Surveyor
            })
        })
        .expect("surveyor");
    let start = app.state_ref().unit(surveyor).expect("surveyor").grid;

    let mut target = None;
    'search: for dy in -3..=3 {
        for dx in -3..=3 {
            let point = max_core::geo::Point::new(start.x + dx, start.y + dy);
            if point == start || !app.state_ref().units_at(point).is_empty() {
                continue;
            }
            if crate::hud::build_move_order(app.state_ref(), surveyor, point).is_some() {
                target = Some(point);
                break 'search;
            }
        }
    }
    let target = target.expect("reachable cell");
    let order = crate::hud::build_move_order(app.state_ref(), surveyor, target).expect("order");

    app.hud_mut().select(Some(surveyor));
    app.hud_mut().pending.push(order.command);
    app.flush_orders();
    app.update_visual_units(0.0);

    let speed0 = app.state_ref().unit(surveyor).expect("surveyor").speed;
    assert!(
        speed0 > 1,
        "the surveyor starts with movement points: {speed0}"
    );

    // One budget window of pixels walks the hull over the cell border; the frame
    // draws the sprite on the simulation pixel.
    let mut ticks = 0;
    while app.state_ref().unit(surveyor).map(|unit| unit.grid) == Some(start) && ticks < 64 {
        app.tick();
        ticks += 1;
    }
    assert_ne!(
        app.state_ref().unit(surveyor).map(|unit| unit.grid),
        Some(start),
        "the order must move the unit in the simulation"
    );
    app.update_visual_units(1.0 / 60.0);

    let unit = app.state_ref().unit(surveyor).expect("surveyor").clone();
    let sim_speed = unit.speed;
    assert!(sim_speed < speed0, "the tick spends movement points");
    assert_eq!(
        app.visual_position(surveyor),
        Some((
            f32::from(unit.x) / max_core::unit_order::GFX_MAP_TILE_SIZE as f32,
            f32::from(unit.y) / max_core::unit_order::GFX_MAP_TILE_SIZE as f32,
        )),
        "the sprite is drawn on the simulation pixel"
    );
    assert_eq!(
        app.displayed_speed(surveyor),
        Some(sim_speed),
        "the panel shows the simulation speed: the sprite has already walked the cell"
    );

    // While the route is walked, the displayed value only falls and always equals
    // the simulation value (there is no frame-side queue any more).
    let mut last = app.displayed_speed(surveyor).expect("speed");
    for _ in 0..400 {
        app.tick();
        app.update_visual_units(1.0 / 60.0);

        let shown = app.displayed_speed(surveyor).expect("speed");
        assert!(
            shown <= last,
            "the displayed speed must not grow while walking: {last} -> {shown}"
        );
        assert_eq!(
            shown,
            app.state_ref().unit(surveyor).expect("surveyor").speed,
            "the panel value is the simulation speed on every frame"
        );
        last = shown;

        if !app
            .state_ref()
            .unit(surveyor)
            .expect("surveyor")
            .has_move_order()
        {
            break;
        }
    }
}

#[test]
fn handshake_patches_default_to_the_assets_path() {
    let config = AppConfig::default();

    assert_eq!(config.handshake_patches, None);
    assert_eq!(
        config.handshake_patches_path(),
        config.patches_res.as_path(),
        "None → хэш из assets-пути patches_res, как раньше"
    );
}

#[test]
fn handshake_patches_override_only_the_hash_path() {
    let config = AppConfig::default().with_handshake_patches("/tmp/nonexistent.res");

    assert_eq!(
        config.handshake_patches_path(),
        Path::new("/tmp/nonexistent.res")
    );
    assert_eq!(
        config.patches_res,
        PathBuf::from("assets/PATCHES.RES"),
        "ассетный путь не меняется"
    );
}

#[test]
fn data_hash_uses_handshake_patches_and_leaves_the_patches_part_empty_when_missing() {
    let dir = temp_dir("handshake_hash");
    let max_res = dir.join("MAX.RES");
    let patches = dir.join("PATCHES.RES");
    std::fs::write(&max_res, b"max-res-bytes").expect("write MAX.RES");
    std::fs::write(&patches, b"patches-bytes").expect("write PATCHES.RES");

    // None → the PATCHES part of the hash is computed by the assets path.
    let assets_only = AppConfig {
        max_res: max_res.clone(),
        patches_res: patches.clone(),
        ..Default::default()
    };
    let hash =
        max_net::DataHash::from_files(&assets_only.max_res, assets_only.handshake_patches_path())
            .expect("hash files");
    assert!(hash.max_res.is_some());
    assert!(
        hash.patches_res.is_some(),
        "None → хэш из assets-пути patches_res"
    );

    // Some(nonexistent path) → an empty PATCHES part, but the assets remain.
    let split = AppConfig {
        max_res,
        patches_res: patches,
        handshake_patches: Some(dir.join("nonexistent.res")),
        ..Default::default()
    };
    let hash = max_net::DataHash::from_files(&split.max_res, split.handshake_patches_path())
        .expect("hash files");
    assert!(hash.max_res.is_some());
    assert!(
        hash.patches_res.is_none(),
        "путь хендшейка не существует → хэш без PATCHES-части (семантика сервера)"
    );
    assert_eq!(
        split.handshake_patches_path(),
        dir.join("nonexistent.res").as_path()
    );

    std::fs::remove_dir_all(dir).ok();
}

/// P1-4 of the two-client diagnosis (`docs/qa/network-diagnosis-2026-12-09.md`
/// §4.4): a lockstep session anchors the palette phase to the shared turn, so the
/// two clients start every turn from the same water/mine/beacon phase. Between
/// turns the clock keeps running on the local frame time, exactly like a local
/// match: a palette frozen for a whole turn reads as "the animations stopped".
///
/// The sprite frame clocks are a separate clock: they must keep advancing on the
/// local frame time while the palette is anchored (the regression that motivated
/// this test — a turn-locked palette must not freeze the unit/building frames).
#[test]
fn a_local_match_keeps_the_frame_palette_clock() {
    let app = App::new(AppConfig::default());

    assert_eq!(app.palette_clock(), crate::anim::PaletteClockPolicy::Frame);
}

#[test]
fn the_lockstep_palette_is_anchored_to_the_turn_and_sprites_follow_the_frame_clock() {
    use max_core::enums::{UnitOrder, UnitOrderState, UnitType};
    use max_core::geo::Point;
    use max_core::team::{TeamId, TeamKind};

    let mut host = App::new(AppConfig::default());
    let mut guest = App::new(AppConfig::default());

    host.set_palette_clock(crate::anim::PaletteClockPolicy::Turn);
    guest.set_palette_clock(crate::anim::PaletteClockPolicy::Turn);
    assert_eq!(host.palette_clock(), crate::anim::PaletteClockPolicy::Turn);

    // A radar (`ANIMATED`, rotates in `ORDER_SENTRY`) and a constructor working
    // on a site: two sprite sequences that must not be tied to the turn.
    for app in [&mut host, &mut guest] {
        app.universe_mut().teams_mut()[0].team_type = TeamKind::Player;
        app.universe_mut().team_units_table_mut()[0] =
            max_core::TeamUnits::with_clan(max_core::TeamClan::Random);

        let radar = app
            .universe_mut()
            .spawn_unit(UnitType::Radar, TeamId::RED, Point::new(20, 20), 0)
            .expect("radar");
        {
            let unit = app.universe_mut().unit_mut(radar).expect("radar");
            unit.orders = UnitOrder::Sentry;
            unit.state = UnitOrderState::ExecutingOrder;
        }
        let builder = app
            .universe_mut()
            .spawn_unit(UnitType::Constructor, TeamId::RED, Point::new(30, 30), 0)
            .expect("builder");
        {
            let unit = app.universe_mut().unit_mut(builder).expect("builder");
            unit.orders = UnitOrder::Build;
            unit.state = UnitOrderState::BuildInProgress;
        }
    }

    for turn in 0..4 {
        host.universe_mut().set_turn_counter(turn);
        guest.universe_mut().set_turn_counter(turn);

        // The first frame of the turn anchors both clients at the same phase.
        host.update_visual_units(1.0 / 60.0);
        guest.update_visual_units(1.0 / 60.0);

        assert_eq!(
            host.color_cycles().step_signature(),
            guest.color_cycles().step_signature(),
            "turn {turn}: both clients start the turn from the same palette phase"
        );
        assert_eq!(
            host.color_cycles().step_signature(),
            max_render::palette::turn_steps(turn),
            "turn {turn}: the anchor is the turn's phase"
        );

        // The palette keeps running on the local frame time between turns.
        let mut host_builder_steps = std::collections::BTreeSet::new();
        let mut guest_builder_steps = std::collections::BTreeSet::new();

        for _ in 0..120 {
            host.update_visual_units(1.0 / 60.0);
            guest.update_visual_units(1.0 / 60.0);

            for id in host.state_ref().unit_ids_in_order() {
                host_builder_steps.insert(host.unit_animation(id).builder_step);
            }
            for id in guest.state_ref().unit_ids_in_order() {
                guest_builder_steps.insert(guest.unit_animation(id).builder_step);
            }
        }

        assert!(
            host.color_cycles().step_signature() != max_render::palette::turn_steps(turn),
            "turn {turn}: the palette animates between the turn anchors"
        );

        // The sprite frame clocks follow the local frame count, not the palette
        // anchor: a locked palette must not freeze a unit or a building frame.
        for app in [&mut host, &mut guest] {
            let animations: Vec<_> = app
                .state_ref()
                .unit_ids_in_order()
                .into_iter()
                .map(|id| app.unit_animation(id))
                .collect();

            assert!(
                animations.iter().any(|anim| anim.sentry_step > 0),
                "turn {turn}: the ANIMATED radar rotates on frame time"
            );
        }

        assert!(
            host_builder_steps.len() > 1,
            "turn {turn}: the host's builder cycle runs on frame time ({host_builder_steps:?})"
        );
        assert!(
            guest_builder_steps.len() > 1,
            "turn {turn}: the guest's builder cycle runs on frame time ({guest_builder_steps:?})"
        );
    }

    // A local match (no lock) keeps the oracle's real-time palette animation.
    let mut local = App::new(AppConfig::default());

    for _ in 0..120 {
        local.update_visual_units(1.0 / 60.0);
    }

    assert!(
        !local.color_cycles().is_static(),
        "a local match still animates the palette with frame time"
    );
}
