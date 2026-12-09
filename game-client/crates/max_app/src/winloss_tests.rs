use max_core::universe::GameUniverse;

use super::*;

#[test]
fn background_index_is_bounded() {
    let mut local = LocalGame::new(crate::local::LocalSetup::default());
    local.outcome = Some(crate::local::LocalOutcome {
        victory: true,
        team: TeamId::RED,
        status: GameUniverse::default().snapshot().evaluate_status(),
        turn_counter: 17,
        player_name: "Tester".to_string(),
    });

    assert!(background_index(&local) < 9);
}

#[test]
fn the_verdict_follows_the_place_or_the_scripted_status() {
    let mut status = GameUniverse::default().snapshot().evaluate_status();

    // A generic multiplayer table: the place decides.
    status.team_status = [WinLossState::Generic; max_core::game::TEAM_SLOTS];
    status.team_rank = [1, 2, 3, 4, 5];
    assert!(local_victory(&status, TeamId::RED));
    assert!(!local_victory(&status, TeamId::GREEN));

    // A scripted mission carries the explicit result.
    status.team_status[1] = WinLossState::Won;
    status.team_status[0] = WinLossState::Lost;
    assert!(local_victory(&status, TeamId::GREEN));
    assert!(!local_victory(&status, TeamId::RED));

    assert_eq!(VERDICT_RECT.ulx, TITLE_RECT.ulx);
    const { assert!(VERDICT_RECT.uly > TITLE_RECT.uly) };
    const { assert!(VERDICT_RECT.uly + VERDICT_RECT.height < 44) };
}

#[test]
fn places_match_the_cpp_table() {
    assert_eq!(PLACES[0], "Eliminated");
    assert_eq!(PLACES[1], "1st place");
    assert_eq!(PLACES[4], "4th place");
}

#[test]
fn ok_button_matches_cpp_rectangle() {
    assert_eq!(OK_RECT, PixelRect::new(293, 458, 72, 19));
    assert!(ok_at(300, 460));
    assert!(!ok_at(10, 10));
}
