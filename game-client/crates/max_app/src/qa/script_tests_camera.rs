//! Parser tests for the camera, burst and viewport-bound enemy commands.
//!
//! Split from `script_tests.rs` under the test-file line limit (Ar8); the
//! helpers mirror it so every check stays local to its command group.

use super::*;

fn one(source: &str) -> Command {
    let steps = parse_script(source).expect("скрипт разбирается");
    assert_eq!(steps.len(), 1, "ожидалась одна команда: {source}");
    steps.into_iter().next().expect("шаг").command
}

#[test]
fn camera_and_burst_commands_are_parsed() {
    // `center` — camera only: a team base or an explicit cell.
    assert_eq!(
        one("center team blue"),
        Command::Center(CenterTarget::Team(2))
    );
    assert_eq!(
        one("center on team GRAY"),
        Command::Center(CenterTarget::Team(3))
    );
    assert_eq!(
        one("center grid 78 64"),
        Command::Center(CenterTarget::Grid(78, 64))
    );
    assert_eq!(
        one("center on cell 74 62"),
        Command::Center(CenterTarget::Grid(74, 62))
    );

    for source in [
        "center",
        "center team",
        "center team nope",
        "center grid 1",
        "center grid 112 0",
        "center nope 1",
    ] {
        assert!(
            parse_script(&format!("{source}\n")).is_err(),
            "должно быть отклонено: {source}"
        );
    }

    // `burst NAME N` / `burst N` — animation frames inside the current tick.
    assert_eq!(
        one("burst 10"),
        Command::Burst {
            name: None,
            frames: 10
        }
    );
    assert_eq!(
        one("burst t05-build 12"),
        Command::Burst {
            name: Some("t05-build".to_string()),
            frames: 12
        }
    );

    for source in ["burst", "burst 0", "burst 241", "burst a b c"] {
        assert!(
            parse_script(&format!("{source}\n")).is_err(),
            "должно быть отклонено: {source}"
        );
    }

    // `click enemy` — optional team filter and viewport-bound picking.
    assert_eq!(
        one("click enemy Mining Station"),
        Command::ClickEnemy {
            name: "Mining Station".to_string(),
            team: None,
            near_viewport: false
        }
    );
    assert_eq!(
        one("click enemy Mining Station team BLUE near viewport"),
        Command::ClickEnemy {
            name: "Mining Station".to_string(),
            team: Some(2),
            near_viewport: true
        }
    );
    assert_eq!(
        one("click enemy Tank near"),
        Command::ClickEnemy {
            name: "Tank".to_string(),
            team: None,
            near_viewport: true
        }
    );

    for source in [
        "click enemy",
        "click enemy team BLUE",
        "click enemy Tank team nope",
        "click enemy Tank team BLUE team GRAY",
    ] {
        assert!(
            parse_script(&format!("{source}\n")).is_err(),
            "должно быть отклонено: {source}"
        );
    }
}
