//! The fixed-step local session update of the SDL UI loop.
//!
//! Split from `main` under HR-2.2; behaviour-neutral.

use super::*;

/// Advances the local match by the planned fixed steps.
pub(crate) fn step_local_session(
    app: &mut App<max_core::universe::LocalDispatcher>,
    screen: &mut Screen,
    ctx: &mut UiContext,
    simulation_steps: u32,
    leaving_after_panel_close: bool,
) {
    if matches!(screen, Screen::InSession { .. })
        && app.local_active()
        && !leaving_after_panel_close
    {
        // The one session skeleton (`poll input → order → fixed ticks → render`).
        // The menu loop already polled the shared event queue above and draws the
        // frame below, so the frame carries only this frame's fixed-step plan:
        // the shared step owns the loop for the local and the lockstep match.
        let update = match max_app::session::session_step(
            app,
            max_app::presentation::SIMULATION_DT,
            &mut max_app::session::LocalMenuFrame {
                steps: simulation_steps,
            },
        ) {
            max_app::session::StepOutcome::Continue(update) => update,
            // The local frame never asks to leave; kept exhaustive for the step.
            max_app::session::StepOutcome::Leave => max_app::local::LocalUpdate::default(),
        };

        if std::env::var_os("MAX_DEBUG_INPUT").is_some() {
            let tick = app.ticks();
            if tick.is_multiple_of(10) || tick <= 60 {
                let player = app.state_ref().player_team();
                let mut units: Vec<String> = app
                    .state_ref()
                    .unit_ids_in_order()
                    .iter()
                    .filter_map(|id| app.state_ref().unit(*id))
                    .filter(|u| u.team == player)
                    .take(12)
                    .map(|u| {
                        // `vX.Y` — the visual position of the sprite: with `dt > 0`
                        // it catches up with `grid` along the actual route.
                        let (vx, vy) = app
                            .visual_position(u.id)
                            .unwrap_or((f32::from(u.grid.x), f32::from(u.grid.y)));
                        format!(
                            "{}@({},{})v{:.1},{:.1}",
                            u.unit_type as u8, u.grid.x, u.grid.y, vx, vy
                        )
                    })
                    .collect();
                units.sort();
                let phase = app
                    .local()
                    .map(|local| local.phase_caption())
                    .unwrap_or_default();
                let selected = app
                    .hud()
                    .selected
                    .map(|id| format!("sel={}", id.0))
                    .unwrap_or_else(|| "sel=-".to_string());
                let preview = app
                    .hud()
                    .preview
                    .as_ref()
                    .map(|preview| preview.len())
                    .unwrap_or(0);
                eprintln!(
                    "[tick {tick}] turn={} phase={phase} {selected} preview={preview} units={}",
                    app.state_ref().turn_counter(),
                    units.join(" ")
                );
                // The minimap click mapping depends on the 2x toggle and on the
                // map size: a live repro that centers the camera through the
                // minimap needs both facts in the trace.
                eprintln!(
                    "[map] size={}x{} minimap_2x={} viewport_origin=({},{})",
                    app.state_ref().map().size.width,
                    app.state_ref().map().size.height,
                    app.hud().panels.minimap_2x,
                    app.viewport().origin().0,
                    app.viewport().origin().1,
                );

                // The AI build-site repro needs the foreign builder and the
                // tape cell of every team, not only the human's units: the
                // driver issues 08/P4 with a map-wide site, so a site that is
                // not under its builder must be visible in the trace
                // (`[site T] builder=… tape=…`). Diagnostics only — without
                // `MAX_DEBUG_INPUT` nothing is printed.
                for team in 0..max_core::game::PLAYER_TEAM_COUNT {
                    let team_id = max_core::team::TeamId(team as u8);
                    let mut units: Vec<String> = Vec::new();
                    let mut site: Option<(
                        max_core::unit::UnitId,
                        max_core::geo::Point,
                        max_core::geo::Point,
                    )> = None;

                    for id in app.state_ref().unit_ids_in_order() {
                        let Some(unit) = app.state_ref().unit(id) else {
                            continue;
                        };
                        if unit.team != team_id {
                            continue;
                        }

                        units.push(format!(
                            "{}@({},{})",
                            unit.unit_type as u8, unit.grid.x, unit.grid.y
                        ));

                        if let Some(cell) = max_core::unit_order::active_build_site(unit) {
                            site = Some((id, unit.grid, cell));
                        }
                    }

                    if units.is_empty() {
                        continue;
                    }

                    eprintln!("[team {team}] units={}", units.join(" "));

                    if let Some((id, builder, cell)) = site {
                        eprintln!(
                            "[site {team}] builder={}@({},{}) tape=({},{}) distance={}",
                            id.0,
                            builder.x,
                            builder.y,
                            cell.x,
                            cell.y,
                            (i32::from(builder.x) - i32::from(cell.x))
                                .abs()
                                .max((i32::from(builder.y) - i32::from(cell.y)).abs())
                        );
                    }
                }
            }
        }

        if let Some(local) = app.local() {
            ctx.status = local.status_line(app.state_ref().turn_counter());
        }

        if update.finished || app.local().is_some_and(|local| local.finished()) {
            *screen = Screen::GameOver;
            ctx.status = "Game over — Enter/Esc returns to the menu".to_string();
        }
    }
}
