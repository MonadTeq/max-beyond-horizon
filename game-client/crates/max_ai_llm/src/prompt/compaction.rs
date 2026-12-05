//! The compaction ladder: the budget loop of `compact` and its trim steps.
//!
//! Split from `prompt` under HR-2.2; behaviour-neutral.

use super::*;

impl PromptCompactor {
    /// Compacts one observation plus the slot's recent events.
    ///
    /// `events` is the per-slot journal (`AiVisibleEvent`, §4.6.2) in `seq` order; only
    /// the newest [`CompactOptions::max_event_lines`] lines are rendered.
    pub fn compact(&self, view: &PlayerView, events: &[AiVisibleEvent]) -> CompactPrompt {
        let own_units = view.own_units.len();
        let event_limit = self.options.max_event_lines.min(events.len());
        let initial = RenderState {
            event_limit,
            unit_limit: usize::MAX,
            radius: self.options.map_window_radius,
        };

        let ladder = render_ladder(initial, own_units, &self.options);
        let mut last: Option<(String, CompactStats)> = None;
        let mut applied: Vec<TrimStep> = Vec::new();
        let mut previous = initial;

        for state in ladder {
            for step in transitions(previous, state) {
                applied.push(step);
            }
            previous = state;

            let (texture, mut stats) = self.render(view, events, state, &applied);
            stats.estimated_tokens = estimate_tokens(&texture);

            if stats.estimated_tokens <= self.options.max_input_tokens {
                stats.over_budget = false;

                return CompactPrompt { texture, stats };
            }

            stats.over_budget = true;
            last = Some((texture, stats));
        }

        // The ladder is exhausted: return the most trimmed texture, flagged so that the
        // caller does not spend tokens on a prompt it cannot afford (§5.3).
        let (texture, mut stats) = last.unwrap_or_else(|| {
            let (texture, mut stats) = self.render(view, events, previous, &applied);
            stats.estimated_tokens = estimate_tokens(&texture);
            stats.over_budget = true;

            (texture, stats)
        });
        stats.over_budget = true;

        CompactPrompt { texture, stats }
    }
}

/// The ladder of render states, from the full texture to the most trimmed one.
fn render_ladder(
    initial: RenderState,
    own_units: usize,
    options: &CompactOptions,
) -> Vec<RenderState> {
    let mut states = vec![initial];
    let push = |states: &mut Vec<RenderState>, state: RenderState| {
        if states.last() != Some(&state) {
            states.push(state);
        }
    };

    // 1. Events first (§5.1).
    let mut state = initial;
    state.event_limit /= 2;
    push(&mut states, state);
    state.event_limit = 0;
    push(&mut states, state);

    // 2. Then the distant units.
    for limit in [16usize, 8, 4] {
        let mut state = state;
        state.unit_limit = state.unit_limit.min(limit).min(own_units.max(1));
        push(&mut states, state);
    }

    // 3. Then the rings of the map.
    state.radius = (state.radius / 2).max(options.min_map_window_radius);
    push(&mut states, state);
    state.radius = options.min_map_window_radius;
    push(&mut states, state);

    states
}

/// Which trim steps turn `from` into `to` (at most one, by construction).
fn transitions(from: RenderState, to: RenderState) -> Vec<TrimStep> {
    if to.event_limit < from.event_limit {
        return vec![TrimStep::DropOldestEvents];
    }

    if to.unit_limit < from.unit_limit {
        return vec![TrimStep::DropDistantUnits];
    }

    if to.radius < from.radius {
        return vec![TrimStep::ShrinkMapWindow];
    }

    Vec::new()
}
