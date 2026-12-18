//! All-AI observation commands: round advancement, frame/base snapshots and report.
//!
//! The commands are QA-only: `snapshot` renders the same real frame as `shot` and
//! crops the base regions from it; `ai_rounds` advances the all-AI match one round
//! at a time and records the per-round trace/diff; `ai_report` writes `log.md` and
//! `summary.txt` into the output directory.

use super::*;

use max_core::classification::UnitTypeClassify;
use max_core::universe::StateRef;

use crate::qa::ai_observe::ShotRecord;
use crate::qa::trace::{DriverNote, DriverOrder};

/// Margin around the base bounding box in a base crop, frame pixels.
const BASE_MARGIN: i32 = 32;
/// Minimum side of a base crop, frame pixels.
const BASE_MIN_SIDE: i32 = 256;

impl QaRunner {
    /// `snapshot NAME` — a full GUI frame plus the base crops of every team.
    pub(crate) fn snapshot(&mut self, name: &str) -> Result<Flow, String> {
        self.ensure_ai_observation()?;

        let turn = self.app.state_ref().turn_counter();
        self.capture_observation(name, turn, false)?;
        self.detail = Some(format!("frames/{name}.png + bases/{name}-<team>.png"));

        Ok(Flow::Continue)
    }

    /// `ai_rounds N` — advance N full rounds of the all-AI match.
    pub(crate) fn ai_rounds(&mut self, count: u32) -> Result<Flow, String> {
        self.ensure_ai_observation()?;

        let mut total_frames = 0usize;

        for _ in 0..count {
            let round_turn = self.app.state_ref().turn_counter();
            let mut frames = 0usize;
            let limit = self.config.frame_limit.max(1);

            while self.app.state_ref().turn_counter() == round_turn {
                if self
                    .app
                    .local()
                    .is_some_and(|local| local.phase == LocalPhase::Finished)
                {
                    let outcome = self.app.local().and_then(|local| local.outcome.clone());
                    return Err(format!(
                        "ai_rounds: the match ended in turn {round_turn} after {total_frames} \
                         frames: {outcome:?}"
                    ));
                }

                self.frame()?;
                frames += 1;
                total_frames += 1;

                if frames > limit {
                    return Err(format!(
                        "ai_rounds: turn {round_turn} did not close in {limit} frames (phase={})",
                        self.phase_label()
                    ));
                }
            }

            let (orders, notes) = self.turn_orders(round_turn);
            let recorded = {
                let QaRunner {
                    app,
                    ai_observation,
                    ..
                } = self;
                let observation = ai_observation
                    .as_mut()
                    .expect("the all-AI observation exists");
                let state = app.state_ref();

                observation.record_round(round_turn, state, orders, notes)
            };

            if !recorded.events.is_empty() {
                if let Some(focus) = recorded.focus {
                    self.app.viewport_mut().center_on_grid(focus.x, focus.y);
                }

                let name = format!("t{round_turn:03}-event");
                self.capture_observation(&name, round_turn, true)?;
            }
        }

        self.detail = Some(format!(
            "{} round(s), {} frames, turn {}",
            count,
            total_frames,
            self.app.state_ref().turn_counter()
        ));

        Ok(Flow::Continue)
    }

    /// `ai_report` — write `log.md` and `summary.txt` to the output directory.
    pub(crate) fn ai_report(&mut self) -> Result<Flow, String> {
        self.ensure_ai_observation()?;
        let Some(observation) = self.ai_observation.as_ref() else {
            return Err("ai_report: an all-AI QA match is required (ai_only on)".to_string());
        };

        let log = crate::qa::ai_report::render_log(observation, &self.app);
        let summary = crate::qa::ai_report::render_summary(observation, &self.app);

        let log_path = self.config.out_dir.join("log.md");
        let summary_path = self.config.out_dir.join("summary.txt");
        std::fs::write(&log_path, log)
            .map_err(|error| format!("ai_report: {}: {error}", log_path.display()))?;
        std::fs::write(&summary_path, summary)
            .map_err(|error| format!("ai_report: {}: {error}", summary_path.display()))?;

        self.detail = Some(format!(
            "{} + {}",
            log_path.display(),
            summary_path.display()
        ));

        Ok(Flow::Continue)
    }

    /// Starts the observation from the current state (the first QA snapshot/round).
    fn ensure_ai_observation(&mut self) -> Result<(), String> {
        if self.ai_observation.is_some() {
            return Ok(());
        }

        let setup = match self.app.local() {
            Some(local) if local.setup.qa_all_ai => local.setup.clone(),
            _ => {
                return Err(
                    "an all-AI QA match is required (ai_only on before setup done)".to_string(),
                )
            }
        };

        self.ai_observation = Some(crate::qa::ai_observe::AiObservation::new(
            setup,
            self.app.state_ref(),
        ));

        Ok(())
    }

    /// Driver orders and diagnostics of `turn`.
    fn turn_orders(&self, turn: i32) -> (Vec<DriverOrder>, Vec<DriverNote>) {
        let mut orders = Vec::new();
        let mut notes = Vec::new();

        if let Some(trace) = self.app.qa_driver_trace() {
            orders.extend(
                trace
                    .orders
                    .iter()
                    .filter(|order| order.turn == turn)
                    .cloned(),
            );
            notes.extend(trace.notes.iter().filter(|note| note.turn == turn).cloned());
        }

        (orders, notes)
    }

    /// Renders and writes one observation snapshot.
    fn capture_observation(&mut self, name: &str, turn: i32, event: bool) -> Result<(), String> {
        let frames_dir = self.config.out_dir.join("frames");
        let bases_dir = self.config.out_dir.join("bases");
        std::fs::create_dir_all(&frames_dir)
            .map_err(|error| format!("snapshot: {}: {error}", frames_dir.display()))?;
        std::fs::create_dir_all(&bases_dir)
            .map_err(|error| format!("snapshot: {}: {error}", bases_dir.display()))?;

        let image = self.render_image()?;
        let frame_rel = format!("frames/{name}.png");
        let frame_path = self.config.out_dir.join(&frame_rel);
        png::write(&frame_path, &image)?;
        self.shots.push(frame_path);

        let teams = self
            .ai_observation
            .as_ref()
            .expect("the all-AI observation exists")
            .playing_teams
            .clone();
        let saved = *self.app.viewport();
        let mut bases = Vec::new();

        for team in teams {
            if let Some(relative) = self.render_base(team, name)? {
                bases.push((team, relative));
            }
        }

        *self.app.viewport_mut() = saved;

        let shot = ShotRecord {
            name: name.to_string(),
            turn,
            event,
            frame: frame_rel,
            bases,
        };
        self.ai_observation
            .as_mut()
            .expect("the all-AI observation exists")
            .shots
            .push(shot);

        Ok(())
    }

    /// Renders the base crop of `team` and returns its relative path.
    fn render_base(&mut self, team: TeamId, name: &str) -> Result<Option<String>, String> {
        let Some(bounds) = team_base_bounds(self.app.state_ref(), team) else {
            return Ok(None);
        };

        let center_x = ((i32::from(bounds.0) + i32::from(bounds.2)) / 2) as i16;
        let center_y = ((i32::from(bounds.1) + i32::from(bounds.3)) / 2) as i16;
        self.app.viewport_mut().center_on_grid(center_x, center_y);

        let image = self.render_image()?;
        let viewport = *self.app.viewport();
        let (x, y, width, height) = base_crop_rect(&viewport, bounds);
        let crop = crop_image(&image, x, y, width, height);

        let relative = format!(
            "bases/{name}-{}.png",
            hud::team_name(team).to_ascii_lowercase()
        );
        let path = self.config.out_dir.join(&relative);
        png::write(&path, &crop)?;
        self.shots.push(path);

        Ok(Some(relative))
    }
}

/// Bounding box (inclusive cells) of a team's base: its stationary structures, or
/// all its real units when it has none.
fn team_base_bounds(state: StateRef<'_>, team: TeamId) -> Option<(i16, i16, i16, i16)> {
    for structures_only in [true, false] {
        let mut bounds: Option<(i16, i16, i16, i16)> = None;

        for id in state.unit_ids_in_order() {
            let Some(unit) = state.unit(id) else {
                continue;
            };

            if unit.team != team || unit.hits == 0 || !unit.unit_type.is_unit() {
                continue;
            }
            if structures_only && unit.is_mobile() {
                continue;
            }

            let size = if unit.is_quad() { 2 } else { 1 };
            let max_x = unit.grid.x + size - 1;
            let max_y = unit.grid.y + size - 1;

            bounds = Some(match bounds {
                None => (unit.grid.x, unit.grid.y, max_x, max_y),
                Some((x0, y0, x1, y1)) => (
                    x0.min(unit.grid.x),
                    y0.min(unit.grid.y),
                    x1.max(max_x),
                    y1.max(max_y),
                ),
            });
        }

        if bounds.is_some() {
            return bounds;
        }
    }

    None
}

/// Frame rectangle of a base crop: the structure bounding box plus a margin, at
/// least [`BASE_MIN_SIDE`] square, clamped to the 448×448 map window.
fn base_crop_rect(
    viewport: &max_render::viewport::Viewport,
    bounds: (i16, i16, i16, i16),
) -> (u32, u32, u32, u32) {
    let (sx0, sy0) = viewport.grid_to_screen(bounds.0, bounds.1);
    let (sx1, sy1) = viewport.grid_to_screen(bounds.2 + 1, bounds.3 + 1);
    let mut left = sx0.min(sx1) - BASE_MARGIN;
    let mut top = sy0.min(sy1) - BASE_MARGIN;
    let mut right = sx0.max(sx1) + BASE_MARGIN;
    let mut bottom = sy0.max(sy1) + BASE_MARGIN;

    let view_width = layout::MAIN_MAP.width;
    let view_height = layout::MAIN_MAP.height;
    let width = (right - left).max(BASE_MIN_SIDE).min(view_width);
    let height = (bottom - top).max(BASE_MIN_SIDE).min(view_height);
    let center_x = (left + right) / 2;
    let center_y = (top + bottom) / 2;
    left = center_x - width / 2;
    top = center_y - height / 2;
    right = left + width;
    bottom = top + height;

    if left < 0 {
        right -= left;
        left = 0;
    }
    if top < 0 {
        bottom -= top;
        top = 0;
    }
    if right > view_width {
        left -= right - view_width;
        right = view_width;
    }
    if bottom > view_height {
        top -= bottom - view_height;
        bottom = view_height;
    }

    let left = left.max(0);
    let top = top.max(0);
    let width = (right - left).max(1) as u32;
    let height = (bottom - top).max(1) as u32;

    (
        (layout::MAIN_MAP.ulx + left) as u32,
        (layout::MAIN_MAP.uly + top) as u32,
        width,
        height,
    )
}

/// Copies a rectangle of a frame into a new image.
fn crop_image(image: &Image, x: u32, y: u32, width: u32, height: u32) -> Image {
    let mut crop = Image::new(width, height);

    for row in 0..height {
        let source_y = y + row;
        if source_y >= image.height {
            break;
        }

        for column in 0..width {
            let source_x = x + column;
            if source_x >= image.width {
                break;
            }

            let offset = (source_y as usize * image.width as usize + source_x as usize) * 3;
            let target = (row as usize * width as usize + column as usize) * 3;
            crop.rgb[target..target + 3].copy_from_slice(&image.rgb[offset..offset + 3]);
        }
    }

    crop
}
