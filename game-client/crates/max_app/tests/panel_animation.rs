//! Left panel opening/closing animation — `MenuLandingSequence`
//! (`origins/max-cpp-port/src/menulandingsequence.cpp`).
//!
//! The oracle covers the left panel with two metal plates (`PANELTOP`/`PANELBTM`)
//! and unveils the interface in 12 frames of 42 ms: the top plate slides **up**,
//! the bottom plate **down**, `step_size = 239 / 12 = 19` px per frame
//! (`menulandingsequence.cpp:72`, `:100-101`, `:107-109`, `:121`). The closing
//! animation is the same 12 frames in reverse (`:152`) after `ICLOS0`.
//!
//! These are integration tests of the public application API: the frame is built
//! by [`App::render_frame`] and the *plate* pixels are compared with the resource
//! the oracle blits, so a wrong offset, a wrong direction or a missing reveal is
//! caught by the image itself, not by a counter.

use std::path::{Path, PathBuf};

use max_app::local::LocalSetup;
use max_app::panel_anim::{PANEL_STEP_COUNT, PANEL_STEP_MS, PANEL_STEP_PX};
use max_app::panels::UiPalette;
use max_app::sfx::Sfx;
use max_app::{App, AppConfig};
use max_assets::image::SimpleImage;
use max_core::team::TeamKind;
use max_render::buffer::{Rgba, RgbaBuffer};
use max_render::layout;

const STEPS: u32 = PANEL_STEP_COUNT;

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

fn fixture_app() -> Option<App> {
    let root = repo_path("origins/max-original");
    let patches = repo_path("tests/fixtures/assets/PATCHES.RES");

    if !root.join("MAX.RES").is_file() || !root.join("COLOR.PAL").is_file() || !patches.is_file() {
        return None;
    }

    let config = AppConfig::default()
        .with_data_dir(&root)
        .with_assets_dir(repo_path("tests/fixtures/assets"))
        .with_mode(max_app::AppMode::Ui);
    let mut app = App::new(config);

    app.init_assets().ok()?;

    let mut setup = LocalSetup::default();

    setup.world = 0;
    setup.team_types = [
        TeamKind::Player,
        TeamKind::Computer,
        TeamKind::None,
        TeamKind::None,
    ];
    app.start_local_game(&setup).ok()?;

    Some(app)
}

/// The two cover plates as the oracle loads them (`MAX.RES`, `PANELTOP`/`PANELBTM`).
struct Plates {
    top: SimpleImage,
    bottom: SimpleImage,
    palette: UiPalette,
}

impl Plates {
    fn of(app: &App) -> Option<Self> {
        let assets = app.assets()?;
        let chrome = assets.chrome.as_ref()?;

        Some(Self {
            top: chrome.panel_top.clone()?,
            bottom: chrome.panel_bottom.clone()?,
            palette: UiPalette::from_assets(assets)?,
        })
    }

    /// The color the oracle's `AnimateStep(offset)` blits at a frame pixel,
    /// `None` — the plate does not cover that pixel (or the pixel is the picture's
    /// transparent index, which the blit skips).
    ///
    /// `menulandingsequence.cpp:100-101`:
    /// `LoadSimpleImage(PANELTOP, ulx, uly - offset, true)` and
    /// `LoadSimpleImage(PANELBTM, ulx, uly + offset, true)`, where the blit
    /// subtracts the picture's own `ulx/uly` (`window_manager.cpp:784-785`).
    fn expected(&self, x: i32, y: i32, offset: i32) -> Option<Rgba> {
        let (image, ulx, uly) = if y < layout::SIDE_PANEL_TOP_HEIGHT - offset {
            (&self.top, 0, -offset)
        } else if y >= layout::SIDE_PANEL_TOP_HEIGHT + offset {
            (&self.bottom, 0, layout::SIDE_PANEL_TOP_HEIGHT + offset)
        } else {
            return None;
        };
        let px = x - (ulx - i32::from(image.ulx));
        let py = y - (uly - i32::from(image.uly));

        if px < 0 || py < 0 || px >= i32::from(image.width) || py >= i32::from(image.height) {
            return None;
        }

        let index = image.pixel(px as u32, py as u32)?;

        if index == image.transparent {
            return None;
        }

        Some(self.palette.rgba(index))
    }

    /// Number of plate pixels among the sampled panel points.
    fn sample(&self, frame: &RgbaBuffer, offset: i32) -> (usize, usize) {
        let mut matched = 0;
        let mut total = 0;

        for y in (0..layout::WINDOW_HEIGHT).step_by(7) {
            for x in (0..layout::SIDE_PANEL_WIDTH).step_by(5) {
                if let Some(expected) = self.expected(x, y, offset) {
                    total += 1;

                    if frame.get(x, y) == Some(expected) {
                        matched += 1;
                    }
                }
            }
        }

        (matched, total)
    }
}

/// `true` — the two frames are identical outside the panel column.
fn outside_the_panel_is_equal(before: &RgbaBuffer, after: &RgbaBuffer) -> bool {
    (0..layout::WINDOW_HEIGHT).all(|y| {
        (layout::SIDE_PANEL_WIDTH..layout::WINDOW_WIDTH)
            .all(|x| before.get(x, y) == after.get(x, y))
    })
}

/// The uncovered start state: no plates, so the frame is the historical one.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_match_frame_is_uncovered_until_the_animation_starts() {
    let Some(app) = fixture_app() else {
        eprintln!("test fixture is missing: origins/max-original/MAX.RES");

        return;
    };

    assert_eq!(app.panel_cover_offset(), None);
    assert!(!app.panel_opening());
    assert!(!app.panel_closing());

    let plates = Plates::of(&app).expect("plates");
    let frame = app.render_frame();
    let (matched, total) = plates.sample(&frame, 0);

    assert!(total > 0, "the sampled panel column is inside the plates");
    assert!(
        matched * 4 < total,
        "a frame without a started animation shows the interface, not the cover \
         plates ({matched} of {total} sampled pixels are plate pixels)"
    );
}

/// `OpenPanel`: `IOPEN0`, then 12 frames of 19 px, the top plate up and the bottom
/// plate down, and the panel uncovered at the end.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn open_panel_slides_the_cover_apart_and_plays_iopen0() {
    let Some(mut app) = fixture_app() else {
        return;
    };

    let baseline = app.render_frame();
    let plates = Plates::of(&app).expect("plates");

    assert!(app.open_panel(), "`OpenPanel` starts once");
    assert_eq!(
        app.take_sounds(),
        vec![Sfx::PanelOpen],
        "`OpenPanel` plays `IOPEN0` (`menulandingsequence.cpp:114`)"
    );
    assert_eq!(Sfx::PanelOpen.tag(), "IOPEN0");
    assert!(!app.open_panel(), "a repeated `OpenPanel` is ignored");

    // Frame 0 (`AnimateStep(0 * step_size)`): the panel is covered by the plates.
    assert_eq!(app.panel_cover_offset(), Some(0));
    assert!(app.panel_opening());
    let covered = app.render_frame();

    assert_ne!(
        covered, baseline,
        "the covered frame is not the interface frame"
    );

    let (matched, total) = plates.sample(&covered, 0);

    assert_eq!(
        matched, total,
        "`PANELTOP`/`PANELBTM` cover the whole panel column on the first frame"
    );

    // Frame 4 (offset 4 * 19 = 76): the top plate stops at row `239 - 76` and the
    // bottom one starts at row `239 + 76` — the interface shows between them.
    for _ in 0..4 {
        app.advance_panel_animation(PANEL_STEP_MS / 1000.0);
    }

    let offset = 4 * PANEL_STEP_PX;

    assert_eq!(app.panel_cover_offset(), Some(offset));

    let half = app.render_frame();
    let (matched, total) = plates.sample(&half, offset);

    assert_eq!(
        matched, total,
        "the plates are drawn at `AnimateStep({offset})`"
    );
    assert!(
        outside_the_panel_is_equal(&covered, &half),
        "the animation moves the plates only: the rest of the frame is unchanged"
    );

    // The strip the top plate left behind is not plate any more: it shows the
    // frame underneath (the oracle restores the snapshot there,
    // `menulandingsequence.cpp:118`). Rows `239 - offset .. 239` of the top half
    // are left of the `PREV_OF` button, so the live controls do not paint them and
    // the strip is exactly the frame the plates slide over.
    assert!(
        layout::SIDE_PANEL_TOP_HEIGHT - offset < layout::SIDE_PANEL_TOP_HEIGHT - 1,
        "the opening leaves an uncovered strip"
    );

    for x in (0..58).step_by(7) {
        assert_eq!(
            half.get(x, layout::SIDE_PANEL_TOP_HEIGHT - 1),
            baseline.get(x, layout::SIDE_PANEL_TOP_HEIGHT - 1),
            "the uncovered strip at ({x}, 238) shows the frame underneath"
        );
    }

    // The rest of the opening: 12 frames of 42 ms in total.
    let mut finished = false;

    for _ in 4..STEPS {
        finished = app.advance_panel_animation(PANEL_STEP_MS / 1000.0);
    }

    assert!(finished, "12 frames of 42 ms finish `OpenPanel`");
    assert_eq!(app.panel_cover_offset(), None, "the plates are dropped");
    assert!(!app.panel_opening());

    // The finished animation is the historical frame again: the interface, from
    // the very same state — byte for byte.
    assert_eq!(
        app.render_frame(),
        baseline,
        "after `OpenPanel` the frame is the plain interface frame again"
    );
}

/// `ClosePanel`: `ICLOS0`, the same 12 frames in reverse, and the panel covered.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn close_panel_puts_the_cover_back_and_plays_iclos0() {
    let Some(mut app) = fixture_app() else {
        return;
    };

    // A panel that never opened is not closed (the oracle's
    // `GameManager_DisplayControlsInitialized`, `menulandingsequence.cpp:142`).
    assert!(!app.close_panel(), "no opening — no closing animation");
    assert!(app.take_sounds().is_empty());

    assert!(app.open_panel());
    let _ = app.take_sounds();

    for _ in 0..STEPS - 1 {
        app.advance_panel_animation(PANEL_STEP_MS / 1000.0);
    }

    let finished = app.advance_panel_animation(PANEL_STEP_MS / 1000.0);

    assert!(finished);
    assert_eq!(app.panel_cover_offset(), None);

    assert!(app.close_panel(), "`ClosePanel` starts from the open panel");
    assert_eq!(
        app.take_sounds(),
        vec![Sfx::PanelClose],
        "`ClosePanel` plays `ICLOS0` (`menulandingsequence.cpp:148`)"
    );
    assert_eq!(Sfx::PanelClose.tag(), "ICLOS0");
    assert_eq!(
        app.panel_cover_offset(),
        Some((STEPS - 1) as i32 * PANEL_STEP_PX),
        "the reverse sequence starts at `(12 - 1 - 0) * step_size`"
    );
    assert!(app.panel_closing());

    for _ in 1..STEPS {
        app.advance_panel_animation(PANEL_STEP_MS / 1000.0);
    }

    assert_eq!(
        app.panel_cover_offset(),
        Some(0),
        "the plates are back at rest"
    );
    assert!(app.advance_panel_animation(PANEL_STEP_MS / 1000.0));
    assert!(
        !app.panel_closing(),
        "the close is over: the driver may leave"
    );
    assert_eq!(
        app.panel_cover_offset(),
        Some(0),
        "the closed panel stays covered"
    );

    let plates = Plates::of(&app).expect("plates");
    let closed = app.render_frame();
    let (matched, total) = plates.sample(&closed, 0);

    assert_eq!(
        matched, total,
        "the closed panel is covered by the plates again"
    );
}

/// The animation is presentation only: it cannot move the snapshot/CRC.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_animation_does_not_touch_the_snapshot() {
    let Some(mut app) = fixture_app() else {
        return;
    };

    let snapshot = app.snapshot();
    let digest = app.digest();

    assert!(app.open_panel());

    for _ in 0..STEPS + 1 {
        app.advance_panel_animation(PANEL_STEP_MS / 1000.0);
        let _ = app.render_frame();
    }

    assert!(app.close_panel());

    for _ in 0..STEPS + 1 {
        app.advance_panel_animation(PANEL_STEP_MS / 1000.0);
        let _ = app.render_frame();
    }

    assert_eq!(
        app.snapshot(),
        snapshot,
        "the panel animation must not change the snapshot bytes"
    );
    assert_eq!(
        app.digest(),
        digest,
        "the panel animation must not change the state digest/CRC"
    );
}

/// `dt = 0` — the QA/golden frame: the animation never advances by itself.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_static_frame_never_advances_the_animation() {
    let Some(mut app) = fixture_app() else {
        return;
    };

    assert!(app.open_panel());

    let frame = app.render_frame();

    for _ in 0..STEPS * 4 {
        assert!(!app.advance_panel_animation(0.0));
        assert_eq!(
            app.panel_cover_offset(),
            Some(0),
            "dt = 0 is a freeze-frame"
        );
    }

    assert_eq!(app.render_frame(), frame, "a static frame is stable");
}
