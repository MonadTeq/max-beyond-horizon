//! The advisor voice inventory (`V_M###`) — the resources and the events that
//! play them.
//!
//! Oracle: `SoundManager::PlayVoice` (`sound_manager.cpp:556-603`) plays a male or
//! female `.spw`; the port keeps the first (male) id of every range, as recorded in
//! `sfx.rs`. The event sites are `GameManager_NotifyEvent`
//! (`game_manager.cpp:3445-3527`), `UnitInfo::SpotByTeam` (`unitinfo.cpp:2810-2837`),
//! `UnitInfo::UpdateProduction` (`:2904-2954`), `UnitsManager_ReactionsToEnemy`
//! (`units_manager.cpp:4736-4739`/`:4913-4915`), `PathRequest`
//! (`pathrequest.cpp:181-182`), `GameManager_DrawTurnTimer` (`:2195-2205`),
//! `SaveLoadMenu_Save` (`saveloadmenu.cpp:621-624`) and
//! `menu_draw_game_over_screen` (`menu.cpp:478-490`).

use max_app::sfx::{Sfx, TeamVoiceEvent};
use max_app::{App, AppConfig};
use max_core::enums::{GameStateType, PlayMode, UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::team::{TeamId, TeamKind};
use max_core::unit::UnitId;
use max_core::universe::GameUniverse;

/// Every fixed event voice of the oracle has a resource tag and the voice flag.
#[test]
fn event_voices_carry_the_oracle_resources() {
    let voices = [
        (Sfx::EnemySpotted, "V_M070"),
        (Sfx::UnderAttack, "V_M229"),
        (Sfx::UnitDestroyed, "V_M234"),
        (Sfx::ReactionFire, "V_M250"),
        (Sfx::SubmarineSpotted, "V_M201"),
        (Sfx::GoldEarned, "V_M276"),
        (Sfx::AmmoLow, "V_M270"),
        (Sfx::PathBlocked, "V_M094"),
        (Sfx::TurnStart, "V_M053"),
        (Sfx::TimerWarning, "V_M272"),
        (Sfx::TimerExpired, "V_M275"),
        (Sfx::SelectStartingLocation, "V_M278"),
        (Sfx::GameSaved, "V_M013"),
        (Sfx::Victory, "V_M283"),
        (Sfx::Defeat, "V_M010"),
        (Sfx::RepairShopReload, "V_M089"),
        (Sfx::RepairShopRepair, "V_M211"),
    ];

    for (sfx, expected) in voices {
        assert_eq!(sfx.tag(), expected);
        assert!(sfx.is_voice(), "{expected} is a voice");
    }

    // `RadarPing` is the one effect of this inventory (`PlaySfx(RADRPING)`).
    assert_eq!(Sfx::RadarPing.tag(), "RADRPING");
    assert!(!Sfx::RadarPing.is_voice());
}

/// The team-dependent ids: the oracle adds `team * N` to the first resource id, and
/// the `F_` variants interleave the names, so the name step differs from the id step.
#[test]
fn team_voice_tags_follow_the_oracle_arithmetic() {
    let families = [
        (
            TeamVoiceEvent::EnemyEcosphere,
            ["V_M098", "V_M103", "V_M108", "V_M113"],
        ),
        (
            TeamVoiceEvent::Winner,
            ["V_M118", "V_M122", "V_M126", "V_M130"],
        ),
        (
            TeamVoiceEvent::RemoteLeft,
            ["V_M025", "V_M031", "V_M037", "V_M043"],
        ),
        (
            TeamVoiceEvent::RemoteTurnEnded,
            ["V_M279", "V_M280", "V_M281", "V_M282"],
        ),
    ];

    for (event, tags) in families {
        for (team, expected) in tags.iter().enumerate() {
            let sfx = Sfx::TeamVoice {
                event,
                team: TeamId(team as u8),
            };
            assert_eq!(sfx.tag(), *expected, "{event:?} team {team}");
            assert!(sfx.is_voice());
        }
    }
}

fn app_with_enemy() -> (App, UnitId) {
    let mut universe = GameUniverse::with_setup(
        GameUniverse::default().snapshot().map().clone(),
        [
            TeamKind::Player,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
    );
    universe.set_player_team(TeamId::RED);
    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_game_state(GameStateType::InGame);

    let enemy = universe
        .spawn_unit(
            UnitType::Tank,
            TeamId::GREEN,
            Point::new(20, 20),
            max_core::access::unit_type_flags(UnitType::Tank),
        )
        .expect("enemy spawned");

    {
        let mut unit = universe.snapshot().unit(enemy).cloned().expect("enemy");
        unit.orders = UnitOrder::Await;
        unit.state = UnitOrderState::ExecutingOrder;
        universe.write_unit(enemy, unit);
    }

    let mut app = App::new(AppConfig::default());
    app.adopt_universe(universe);

    (app, enemy)
}

/// The first frame of a match — `GameManager_InitGame` (`game_manager.cpp:2510-2511`)
/// — opens the advisor voice with `V_M053`; the landing sequence is the shared
/// entry point of a local, network and loaded-mission match.
#[test]
fn the_landing_sequence_opens_the_match_with_v_m053() {
    let (mut app, _) = app_with_enemy();
    app.take_sounds();

    assert!(app.begin_match_landing_sequence());
    let sounds = app.take_sounds();

    assert!(
        sounds.contains(&Sfx::TurnStart),
        "the match starts with the advisor line: {sounds:?}"
    );
    assert!(
        sounds.contains(&Sfx::PanelOpen),
        "the panel still opens with IOPEN0: {sounds:?}"
    );
}

/// `UnitInfo::SpotByTeam` (`unitinfo.cpp:2836-2837`): an own submarine surfaced by an
/// enemy is voiced with `V_M201` on the owner's client.
#[test]
fn an_own_submarine_spotted_by_an_enemy_is_voiced() {
    let (mut app, _) = app_with_enemy();
    let submarine = app
        .universe_mut()
        .spawn_unit(
            UnitType::Submarine,
            TeamId::RED,
            Point::new(10, 10),
            max_core::access::unit_type_flags(UnitType::Submarine),
        )
        .expect("submarine spawned");
    {
        let mut unit = app.state_ref().unit(submarine).cloned().expect("submarine");
        unit.orders = UnitOrder::Await;
        unit.state = UnitOrderState::ExecutingOrder;
        app.universe_mut().write_unit(submarine, unit);
    }

    app.take_sounds();
    app.universe_mut().spot_by_team(submarine, TeamId::GREEN);
    app.tick();

    assert!(
        app.sounds().contains(&Sfx::SubmarineSpotted),
        "the surfaced own submarine is voiced: {:?}",
        app.sounds()
    );
}

/// `UnitInfo::SpotByTeam` → `RadarPing` (`unitinfo.cpp:2833-2834`) and the advisor
/// `V_M070` only when the unit is outside the map view
/// (`GameManager_NotifyEvent`, `game_manager.cpp:3465-3467`).
#[test]
fn a_spotted_enemy_plays_the_radar_ping_and_the_off_screen_voice() {
    let (mut app, enemy) = app_with_enemy();
    // Look at the west edge, far from the enemy at (20,20).
    app.viewport_mut().center_on_grid(0, 0);
    app.take_sounds();

    app.universe_mut().spot_by_team(enemy, TeamId::RED);
    app.tick();

    let sounds = app.sounds();
    assert!(
        sounds.contains(&Sfx::RadarPing),
        "the radar ping is an effect: {sounds:?}"
    );
    assert!(
        sounds.contains(&Sfx::EnemySpotted),
        "an off-screen enemy is voiced: {sounds:?}"
    );
}

/// A spotted enemy inside the map view keeps the radar ping and stays silent
/// (`GameManager_IsInsideMapView` gates `V_M070`).
#[test]
fn a_spotted_enemy_inside_the_view_is_not_voiced() {
    let (mut app, enemy) = app_with_enemy();
    app.viewport_mut().center_on_grid(20, 20);
    app.take_sounds();

    app.universe_mut().spot_by_team(enemy, TeamId::RED);
    app.tick();

    let sounds = app.sounds();
    assert!(sounds.contains(&Sfx::RadarPing), "{sounds:?}");
    assert!(
        !sounds.contains(&Sfx::EnemySpotted),
        "the advisor only speaks about off-screen units: {sounds:?}"
    );
}
