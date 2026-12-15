use super::*;

use max_core::enums::Surface;
use max_core::geo::{Point, MAP_TILES};

use crate::landing::{LANDING_AREA, LANDING_CELL};
use crate::setup::GameSetupForm;
use crate::ui::{InputEvent, Key};

/// A one-human start flow stopped on the landing screen of a land-only planet.
fn landing_flow() -> PreGameFlow {
    let surface = SurfaceMap::from_tiles([Surface::LAND; MAP_TILES]);
    let mut setup = LocalSetup::default();
    setup.world = 0;
    setup.team_types = [
        TeamKind::Player,
        TeamKind::None,
        TeamKind::None,
        TeamKind::None,
    ];

    PreGameFlow {
        setup,
        form: GameSetupForm::default(),
        pending: Vec::new(),
        stage: PreGameStage::Landing(LandingScreen::new(TeamId::RED, 0, surface)),
        surface: None,
        terrain: None,
        status: String::new(),
        landing_confirm_pending: false,
    }
}

/// A valid cell of the land-only surface: the center of grid cell 30,22.
fn valid_click() -> (i32, i32) {
    (
        LANDING_AREA.ulx + 30 * LANDING_CELL + LANDING_CELL / 2,
        LANDING_AREA.uly + 22 * LANDING_CELL + LANDING_CELL / 2,
    )
}

#[test]
fn a_valid_click_confirms_after_the_ring_expansion() {
    let mut flow = landing_flow();
    let (x, y) = valid_click();

    let outcome = apply_input(&mut flow, InputEvent::MouseClick(x, y), false);

    assert_eq!(outcome, PreGameOutcome::None);
    assert!(
        matches!(flow.stage, PreGameStage::Landing(_)),
        "the site select stays open while the rings expand"
    );
    assert_eq!(flow.setup.start_positions[0], None);

    assert!(
        !flow.advance_landing_animation(0.0),
        "dt = 0 keeps the settled frame and the pending site"
    );
    assert!(!flow.advance_landing_animation(0.1));
    assert!(
        matches!(flow.stage, PreGameStage::Landing(_)),
        "the expansion is still running at 100 ms"
    );
    assert!(flow.advance_landing_animation(0.5));
    assert!(flow.finished());
    assert_eq!(flow.setup.start_positions[0], Some(Point::new(30, 22)));
}

#[test]
fn enter_confirms_without_waiting_for_the_expansion() {
    let mut flow = landing_flow();
    let (x, y) = valid_click();

    apply_input(&mut flow, InputEvent::MouseClick(x, y), false);
    let outcome = apply_input(&mut flow, InputEvent::Key(Key::Enter), false);

    assert_eq!(outcome, PreGameOutcome::Confirmed);
    assert!(flow.finished());
    assert_eq!(flow.setup.start_positions[0], Some(Point::new(30, 22)));
}

#[test]
fn an_invalid_click_does_not_arm_a_confirmation() {
    let mut flow = landing_flow();
    // Column 30 is land, but the 4×4 block of cell 0,0 leaves the map.
    let (x, y) = (LANDING_AREA.ulx + 2, LANDING_AREA.uly + 2);

    let outcome = apply_input(&mut flow, InputEvent::MouseClick(x, y), false);

    assert_eq!(outcome, PreGameOutcome::None);
    assert!(matches!(flow.stage, PreGameStage::Landing(_)));
    assert!(!flow.advance_landing_animation(1.0));
    assert!(
        matches!(flow.stage, PreGameStage::Landing(_)),
        "an invalid cell keeps the site select open"
    );
}
