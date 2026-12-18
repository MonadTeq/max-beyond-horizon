//! Markdown and summary rendering of the QA all-AI GUI observation.
//!
//! The report and summary are derived from the recorded rounds (driver commands,
//! state diffs, snapshots) and from the final state/driver statistics of the running
//! application. All paths are relative to the artifact directory.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use max_core::team::TeamId;

use crate::qa::ai_observe::{AiObservation, RoundRecord, ShotRecord};

mod detail;

use detail::{
    change_text, describe_order, link, render_driver_summary, render_final_state, render_outcomes,
    shot_kind, team_label,
};

/// Renders `summary.txt` for the observation.
pub(crate) fn render_summary(observation: &AiObservation, app: &crate::App) -> String {
    detail::render_summary(observation, app)
}

/// Renders `log.md` for the observation.
pub(crate) fn render_log(observation: &AiObservation, app: &crate::App) -> String {
    let mut out = String::new();
    let final_objects = crate::qa::ai_observe::capture_objects(app.state_ref());
    let state_count = observation.shots.iter().filter(|shot| !shot.event).count();
    let event_count = observation.shots.len() - state_count;

    let _ = writeln!(
        out,
        "# AI-vs-AI GUI observation — {} turns\n",
        observation.rounds.len()
    );
    let _ = writeln!(
        out,
        "- **Harness:** `qa/scripts/ai-vs-ai-gui.qa` through the `qa_run` script driver; \
         every frame is the real in-game render (not a state dump)."
    );
    let _ = writeln!(
        out,
        "- **Slots:** {} — no human slots.",
        slots_line(observation, app)
    );
    let _ = writeln!(
        out,
        "- **Visibility:** `Visibility::Full` for both drivers (unfair manifest); \
         simulation `AiState::all_visible = {}`; presentation `nofow on`.",
        app.state_ref().ai().all_visible
    );
    let _ = writeln!(
        out,
        "- **Match:** seed {}; play mode {:?}; victory {:?}, limit {}; world index {}.",
        observation.setup.seed,
        observation.setup.play_mode,
        observation.setup.victory_type,
        observation.setup.victory_limit,
        observation.setup.world
    );
    let _ = writeln!(
        out,
        "- **Baseline:** turn {}; {} starting real units.",
        observation.initial_turn,
        observation.initial_units.len()
    );
    let _ = writeln!(
        out,
        "- **Rounds:** {}; final turn {}; game over: {}.",
        observation.rounds.len(),
        app.state_ref().turn_counter(),
        app.local().is_some_and(|local| local.outcome.is_some())
    );
    let _ = writeln!(
        out,
        "- **Snapshots:** {} state frames (every 5 turns plus the final state), \
         {} key-event frames; {} base crops in `bases/`.",
        state_count,
        event_count,
        observation
            .shots
            .iter()
            .map(|shot| shot.bases.len())
            .sum::<usize>()
    );
    let _ = writeln!(
        out,
        "- **Files:** frames in `frames/`, base crops in `bases/`.\n"
    );

    render_snapshot_index(&mut out, observation);
    render_rounds(&mut out, observation);

    let _ = writeln!(out, "## Final analysis\n");
    render_outcomes(&mut out, observation);
    render_final_state(&mut out, observation, app, &final_objects);
    render_driver_summary(&mut out, observation, app);

    out
}

fn slots_line(observation: &AiObservation, app: &crate::App) -> String {
    let mut parts = Vec::new();

    for team in &observation.playing_teams {
        let driver = observation.setup.team_drivers
            [usize::from(team.0) % observation.setup.team_drivers.len()]
        .as_ref()
        .map(|id| id.as_str())
        .unwrap_or("builtin");
        let fairness = app
            .driver_host
            .manifest(*team)
            .map(|manifest| format!("{:?}", manifest.fairness))
            .unwrap_or_else(|| "none".to_string());
        parts.push(format!(
            "{} `{driver}` (Computer, External, manifest {fairness})",
            team_label(*team)
        ));
    }

    parts.join("; ")
}

fn render_snapshot_index(out: &mut String, observation: &AiObservation) {
    let _ = writeln!(out, "## Snapshot index\n");
    let teams: Vec<TeamId> = observation.playing_teams.clone();
    let mut shots: Vec<&ShotRecord> = observation.shots.iter().collect();
    shots.sort_by_key(|shot| (shot.turn, shot.event, shot.name.clone()));

    let mut header = String::from("| Turn | Kind | Frame |");
    for team in &teams {
        let _ = write!(header, " {} base |", team_label(*team));
    }
    let _ = writeln!(out, "{header}");
    let mut divider = String::from("|---|---|---|");
    for _ in &teams {
        divider.push_str("---|");
    }
    let _ = writeln!(out, "{divider}");

    for shot in shots {
        let kind = shot_kind(observation, shot);
        let mut row = format!("| {} | {} | {} |", shot.turn, kind, link(&shot.frame));

        for team in &teams {
            let path = shot
                .bases
                .iter()
                .find(|(shot_team, _)| shot_team == team)
                .map(|(_, path)| path.as_str());
            match path {
                Some(path) => {
                    let _ = write!(row, " {} |", link(path));
                }
                None => row.push_str(" — |"),
            }
        }

        let _ = writeln!(out, "{row}");
    }

    let _ = writeln!(out);
}

fn render_rounds(out: &mut String, observation: &AiObservation) {
    let _ = writeln!(out, "## Per-turn log\n");
    let _ = writeln!(
        out,
        "A turn is one full round (both AI slots). \"State\" snapshots are taken at the start \
         of the turn; \"event\" snapshots are taken after the round that produced the listed \
         keys. `build`/`produce` orders are issued by constructors/engineers and factories \
         respectively; `built`/`produced`/`lost`/`damaged` are observed state changes.\n"
    );

    for record in &observation.rounds {
        let _ = writeln!(out, "### Turn {}\n", record.turn);

        let shots: Vec<&ShotRecord> = observation
            .shots
            .iter()
            .filter(|shot| shot.turn == record.turn)
            .collect();
        if shots.is_empty() {
            let _ = writeln!(out, "**Snapshots:** none.");
        } else {
            let mut links = Vec::new();
            for shot in &shots {
                let kind = if shot.event { "event" } else { "state" };
                links.push(format!("{kind} {}", link(&shot.frame)));
            }
            let _ = writeln!(out, "**Snapshots:** {}", links.join(" · "));
        }

        for shot in &shots {
            if !shot.event {
                let _ = writeln!(out, "\n![Turn {}]({})", record.turn, shot.frame);
            }
        }
        let _ = writeln!(out);

        for team in &observation.playing_teams {
            render_team_turn(out, observation, record, *team);
        }
    }
}

fn render_team_turn(
    out: &mut String,
    observation: &AiObservation,
    record: &RoundRecord,
    team: TeamId,
) {
    let _ = writeln!(out, "**{}**", team_label(team));

    let mut lines: Vec<String> = Vec::new();

    for order in record.orders.iter().filter(|order| order.team == team) {
        if let Some(described) = describe_order(&order.command, &observation.history) {
            lines.push(format!("- {}: {}", described.kind, described.text));
        }
    }

    let notes: Vec<String> = record
        .notes
        .iter()
        .filter(|note| note.team == team)
        .map(|note| note.text.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    for note in notes {
        lines.push(format!("- driver note: {note}"));
    }

    for change in record.built.iter().filter(|change| change.team == team) {
        lines.push(format!("- built: {}", change_text(change)));
    }
    for change in record.produced.iter().filter(|change| change.team == team) {
        lines.push(format!("- produced: {}", change_text(change)));
    }
    for change in record.lost.iter().filter(|change| change.team == team) {
        lines.push(format!("- lost: {}", change_text(change)));
    }
    for damage in record.damaged.iter().filter(|damage| damage.team == team) {
        lines.push(format!(
            "- damaged: {} #{} at ({},{}) hits {} → {}",
            crate::buildmenu::unit_name(damage.unit_type),
            damage.id,
            damage.grid.x,
            damage.grid.y,
            damage.before,
            damage.after
        ));
    }

    if lines.is_empty() {
        lines.push("- no orders and no state change".to_string());
    }

    for line in lines {
        let _ = writeln!(out, "{line}");
    }
    let _ = writeln!(out);
}
