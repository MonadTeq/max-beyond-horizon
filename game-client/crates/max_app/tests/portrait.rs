//! Portrait `WINDOW_CORNER_FLIC`: type → FLC mapping, frame 0, 15 FPS animation,
//! stopping at `dt = 0` and falling back to the sprite.
//!
//! Oracle — `origins/max-cpp-port/src/game_manager.cpp`:
//!
//! * `GameManager_MenuUnitSelect` → `GameManager_MenuCreateFlic(unit_type)`:
//!   FLC from `Unit::GetFlicsAnimation()` (`F_*` resource of MAX.RES → `*.FLC`);
//! * **stopped by default** (`GameManager_PlayFlic = false`, `:3016`);
//! * a click on the portrait below the 14 px name strip toggles playback
//!   (`:6637-6642`); the strip itself opens the in-place rename;
//! * `Play`/`Pause` panel buttons start/stop it (`:1007-1010`);
//! * `GameManager_AdvanceFlic`: frame change once per `TIMER_FPS_TO_MS(15)`, only
//!   while playing and `settings["effects"]` is on (`:7042`);
//! * clearing the selection — `GameManager_MenuDeleteFlic` + a black window.
//!
//! The test requires the game data (`origins/max-original/`); a missing data set fails the test. (like `unit_sprites.rs`).

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::cargo_unit_data;
use max_app::panels::UiPalette;
use max_app::{App, AppConfig, Assets};
use max_core::enums::{UnitType, UNIT_END};
use max_core::geo::Point;
use max_core::team::{TeamId, TeamKind};
use max_render::buffer::RgbaBuffer;
use max_render::layout;

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

fn config() -> Option<AppConfig> {
    let max_res = repo_path("origins/max-original/MAX.RES");
    let color_pal = repo_path("origins/max-original/COLOR.PAL");
    let patches = repo_path("tests/fixtures/assets/PATCHES.RES");

    if !max_res.is_file() || !color_pal.is_file() || !patches.is_file() {
        eprintln!("portrait: нет данных — нет данных игры рядом с репозиторием");
        return None;
    }

    Some(
        AppConfig::default()
            .with_data_dir(repo_path("origins/max-original"))
            .with_assets_dir(repo_path("tests/fixtures/assets")),
    )
}

/// `App` with loaded assets.
fn app() -> Option<App> {
    let mut app = App::new(config()?);

    app.init_assets().ok()?;

    Some(app)
}

fn assets(app: &App) -> &Assets {
    app.assets().expect("ассеты загружены")
}

/// Spawns a unit and selects it.
fn select(app: &mut App, unit_type: UnitType) -> max_core::unit::UnitId {
    let id = app
        .universe_mut()
        .spawn_unit(unit_type, TeamId::RED, Point::new(20, 20), 0)
        .expect("юнит создан");

    app.select_unit(Some(id));

    id
}

/// Pixels of the portrait area from the 640×480 frame.
fn portrait_region(frame: &RgbaBuffer) -> Vec<[u8; 4]> {
    let area = layout::CORNER_FLIC;
    let mut out = Vec::with_capacity((area.width * area.height) as usize);

    for y in area.uly..area.uly + area.height {
        for x in area.ulx..area.ulx + area.width {
            let pixel = frame.get(x, y).expect("пиксель в кадре");

            out.push([pixel.r, pixel.g, pixel.b, pixel.a]);
        }
    }

    out
}

/// Draws the frame with panels (like `App::render_frame` in a 1:1 window).
fn render(app: &App) -> RgbaBuffer {
    let mut frame = RgbaBuffer::new(layout::WINDOW_WIDTH as u32, layout::WINDOW_HEIGHT as u32);

    if let Some(panels) = assets(app).panels.as_ref() {
        panels.draw(&mut frame, app);
    }

    frame
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn every_unit_type_with_flics_maps_to_a_loaded_128x128_animation() {
    if original_data::original_data_missing() {
        return;
    }
    let app = app().expect(concat!("test fixture is missing: ", stringify!(app())));
    let assets = assets(&app);

    let mut with_flic = 0usize;
    let mut tags = std::collections::BTreeSet::new();
    let mut missing = Vec::new();

    for index in 0..UNIT_END {
        let unit_type = UnitType::try_from(index).expect("тип 0..92");
        let Some(tag) = cargo_unit_data::unit_flic(unit_type) else {
            continue;
        };

        assert!(tag.starts_with("F_"), "{unit_type:?}: тег {tag}");

        let Some(flic) = assets.flic(unit_type) else {
            missing.push((unit_type, tag));
            continue;
        };

        assert_eq!((flic.width(), flic.height()), (128, 128), "{tag}: размер");
        assert!(
            flic.is_animated() || flic.frame_count() == 1,
            "{tag}: кадры"
        );
        assert!(
            (1..=30).contains(&flic.frame_count()),
            "{tag}: {}",
            flic.frame_count()
        );

        with_flic += 1;
        tags.insert(tag.to_string());
    }

    assert_eq!(with_flic, 70, "70 типов получают FLC-анимацию портрета");
    assert_eq!(tags.len(), 70, "70 различных F_*-ресурсов");
    // The only data gap: `MASTER` references `F_MASTER`, which is
    // absent from MAX.RES (as well as the body sprite — `UNIT_TYPES_WITHOUT_SPRITE_DATA`).
    assert_eq!(
        missing,
        vec![(UnitType::MasterBuilder, "F_MASTER")],
        "ожидался только MASTER/F_MASTER"
    );
    assert!(assets.flic(UnitType::MasterBuilder).is_none());
    assert_eq!(assets.flic_count(), 70, "загружены 70 FLC портретов");

    // The other 22 types — without animation (debris, explosions, missiles, HARVSTER, WALDO).
    let without = (0..UNIT_END)
        .map(|index| UnitType::try_from(index).unwrap())
        .filter(|unit_type| cargo_unit_data::unit_flic(*unit_type).is_none())
        .count();

    assert_eq!(without, 22, "22 типа без F_*");
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn portrait_draws_the_flc_first_frame_and_dt_zero_keeps_it_still() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = app().expect(concat!("test fixture is missing: ", stringify!(app())));

    let id = select(&mut app, UnitType::Tank);
    let portrait = app.portrait().expect("FLC-анимация танка");

    assert_eq!(portrait.unit(), id);
    assert_eq!(portrait.unit_type(), UnitType::Tank);
    assert_eq!(portrait.frame_index(), 0, "выделили — кадр 0");
    assert!(portrait.is_animated(), "у TANK.FLC 30 кадров");
    // The frame is not empty: index 0 — the black FLC background, but the tank takes hundreds of pixels.
    assert!(
        portrait
            .frame()
            .pixels
            .iter()
            .filter(|pixel| **pixel != 0)
            .count()
            > 1000,
        "кадр 0 пустой"
    );

    // QA frames: `dt = 0` does not move the animation (golden determinism).
    for _ in 0..600 {
        app.update_portrait(0.0);
    }

    assert_eq!(app.portrait().unwrap().frame_index(), 0);
    assert_eq!(app.portrait().unwrap().elapsed(), 0.0);

    // The panel frame matches the FLC frame colored by the window palette
    // (C++: `win_draw_rect` translates indices with the system palette).
    let frame = render(&app);
    let region = portrait_region(&frame);
    let palette = UiPalette::from_assets(assets(&app)).unwrap();
    let flc = app.portrait().unwrap().frame();
    let area = layout::CORNER_FLIC;

    // Rows 0..19 are taken by the name/status (drawn over the frame) — we compare below.
    for y in 20..area.height {
        for x in 0..area.width {
            let index = flc.pixels[y as usize * flc.width + x as usize];
            let expected = palette.rgba(index);
            let actual = region[y as usize * area.width as usize + x as usize];

            assert_eq!(
                actual,
                [expected.r, expected.g, expected.b, expected.a],
                "портрет {x},{y} не совпал с кадром FLC"
            );
        }
    }
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn portrait_advances_at_fifteen_fps_and_loops() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = app().expect(concat!("test fixture is missing: ", stringify!(app())));

    select(&mut app, UnitType::Tank);
    // The original starts stopped (`GameManager_PlayFlic = false`): the player
    // must press Play or click the portrait before frames move.
    app.set_portrait_playing(true);

    // One FLC frame = 1/15 s (`GameManager_AdvanceFlic`).
    app.update_portrait(1.0 / 15.0);
    assert_eq!(app.portrait().unwrap().frame_index(), 1);

    app.update_portrait(1.0 / 15.0);
    assert_eq!(app.portrait().unwrap().frame_index(), 2);

    // Looping: 30 frames — 0 again (`animate = 2`).
    for _ in 0..28 {
        app.update_portrait(1.0 / 15.0);
    }
    assert_eq!(app.portrait().unwrap().frame_index(), 0);

    // The second frame really differs (animation, not a static image).
    let first = app.portrait().unwrap().frame().pixels.clone();

    app.update_portrait(1.0 / 15.0);
    assert_ne!(app.portrait().unwrap().frame().pixels, first);
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn clearing_the_selection_paints_the_portrait_black() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = app().expect(concat!("test fixture is missing: ", stringify!(app())));

    select(&mut app, UnitType::Tank);
    assert!(app.portrait().is_some());

    app.select_unit(None);
    assert!(app.portrait().is_none(), "анимация освобождена");

    let region = portrait_region(&render(&app));

    assert!(
        region.iter().all(|pixel| *pixel == [0, 0, 0, 255]),
        "без выделения окно портрета должно быть чёрным (FillOrRestoreWindow)"
    );
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn type_without_flic_falls_back_to_the_sprite() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = app().expect(concat!("test fixture is missing: ", stringify!(app())));

    // Debris (LRGRUBLE) has no `F_*`, but has a sprite — drawn ×2.
    select(&mut app, UnitType::LargeRubble);

    assert!(app.portrait().is_none(), "FLC у обломков нет");

    let region = portrait_region(&render(&app));
    let painted = region
        .iter()
        .filter(|pixel| **pixel != [0, 0, 0, 255])
        .count();

    assert!(
        painted > 100,
        "fallback-спрайт не нарисован ({painted} пикселей)"
    );
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn switching_units_rebuilds_the_animation_from_frame_zero() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = app().expect(concat!("test fixture is missing: ", stringify!(app())));

    select(&mut app, UnitType::Tank);
    app.set_portrait_playing(true);
    app.update_portrait(0.5);
    assert_ne!(app.portrait().unwrap().frame_index(), 0);

    let id = select(&mut app, UnitType::Infantry);

    assert_eq!(app.portrait().unwrap().unit(), id);
    assert_eq!(app.portrait().unwrap().unit_type(), UnitType::Infantry);
    assert_eq!(
        app.portrait().unwrap().frame_index(),
        0,
        "новый юнит — кадр 0"
    );
    assert!(
        app.portrait_playing(),
        "C++ `MenuCreateFlic` не сбрасывает `GameManager_PlayFlic`"
    );
}

/// `GameManager_PlayFlic` starts `false` (`game_manager.cpp:3016`): a fresh
/// selection shows frame 0 and **does not advance** even when frames run.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn portrait_is_stopped_by_default() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = app().expect(concat!("test fixture is missing: ", stringify!(app())));

    select(&mut app, UnitType::Tank);
    assert!(!app.portrait_playing(), "по умолчанию анимация остановлена");

    for _ in 0..60 {
        app.update_portrait(1.0 / 15.0);
    }

    assert_eq!(
        app.portrait().unwrap().frame_index(),
        0,
        "без Play/клика портрет остаётся на первом кадре"
    );
    assert_eq!(app.portrait().unwrap().elapsed(), 0.0);
}

/// A left click **below** the 14 px name strip toggles the playback
/// (`game_manager.cpp:6637-6642`); a click on the strip opens the rename
/// (`Gamemanager_FlicButton`, `:4088-4092`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_click_on_the_portrait_toggles_the_animation() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = app().expect(concat!("test fixture is missing: ", stringify!(app())));

    select(&mut app, UnitType::Tank);
    // The rename button is enabled only for an own unit of a player team
    // (`game_manager.cpp:7149`).
    app.universe_mut().teams_mut()[TeamId::RED.0 as usize].team_type = TeamKind::Player;

    let area = layout::CORNER_FLIC;
    let x = area.ulx + area.width / 2;
    let y = area.uly + max_app::portrait::NAME_STRIP_HEIGHT + 20;

    // Press + release, like a real click (`InputEvent::MouseClick` then `MouseRelease`).
    max_app::ui::handle_session_input(&mut app, max_app::ui::InputEvent::MouseClick(x, y));
    max_app::ui::handle_session_input(&mut app, max_app::ui::InputEvent::MouseRelease(x, y));
    assert!(
        app.portrait_playing(),
        "клик по портрету запускает вращение"
    );

    app.update_portrait(1.0 / 15.0);
    assert_eq!(app.portrait().unwrap().frame_index(), 1);

    // The next click stops it; the frozen frame stays.
    max_app::ui::handle_session_input(&mut app, max_app::ui::InputEvent::MouseClick(x, y));
    max_app::ui::handle_session_input(&mut app, max_app::ui::InputEvent::MouseRelease(x, y));
    assert!(!app.portrait_playing());
    let frozen = app.portrait().unwrap().frame_index();
    app.update_portrait(1.0 / 15.0);
    assert_eq!(app.portrait().unwrap().frame_index(), frozen);

    // The name strip keeps the rename (`Gamemanager_FlicButton`).
    let strip_y = area.uly + 2;
    max_app::ui::handle_session_input(&mut app, max_app::ui::InputEvent::MouseClick(x, strip_y));
    assert!(
        app.unit_rename().is_some(),
        "клик по полоске имени открывает переименование"
    );
    assert!(
        !app.portrait_playing(),
        "переименование не запускает анимацию"
    );
}

/// `Play`/`Pause` panel buttons are the C++ `1007`/`1008`
/// (`GameManager_MenuClickPlayFlicButton`/`PauseFlicButton`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn play_and_pause_panel_buttons_control_the_portrait() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = app().expect(concat!("test fixture is missing: ", stringify!(app())));

    select(&mut app, UnitType::Tank);

    let play = layout::PLAY_BUTTON;
    let pause = layout::PAUSE_BUTTON;
    let (px, py) = (play.ulx + play.width / 2, play.uly + play.height / 2);
    let (sx, sy) = (pause.ulx + pause.width / 2, pause.uly + pause.height / 2);

    // GNW buttons act on the release over the pressed one.
    max_app::ui::handle_session_input(&mut app, max_app::ui::InputEvent::MouseClick(px, py));
    max_app::ui::handle_session_input(&mut app, max_app::ui::InputEvent::MouseRelease(px, py));
    assert!(app.portrait_playing(), "PLAY_OF запускает портрет");

    max_app::ui::handle_session_input(&mut app, max_app::ui::InputEvent::MouseClick(sx, sy));
    max_app::ui::handle_session_input(&mut app, max_app::ui::InputEvent::MouseRelease(sx, sy));
    assert!(!app.portrait_playing(), "PAUSE_OF останавливает портрет");
}
