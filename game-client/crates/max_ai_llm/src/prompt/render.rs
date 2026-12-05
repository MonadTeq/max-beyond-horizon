//! Section renderers of the compact texture: header, map, units, economy, research and events.
//!
//! Split from `prompt` under HR-2.2; behaviour-neutral.

use super::*;

impl PromptCompactor {
    /// Renders one state of the ladder.
    pub(super) fn render(
        &self,
        view: &PlayerView,
        events: &[AiVisibleEvent],
        state: RenderState,
        trims: &[TrimStep],
    ) -> (String, CompactStats) {
        let mut texture = String::new();
        let mut sections = Vec::new();

        // 1. Header.
        let mut header = String::new();
        self.render_header(view, &mut header);
        sections.push(SectionStat {
            name: "header",
            tokens: estimate_tokens(&header),
        });
        texture.push_str(&header);

        // 2. Map.
        let mut map = String::new();
        let map_cells = self.render_map(view, state.radius, &mut map);
        sections.push(SectionStat {
            name: "map",
            tokens: estimate_tokens(&map),
        });
        texture.push_str(&map);

        // 3. Own units (nearest first when the unit budget trims the list).
        let mut own = String::new();
        let rendered_units = self.render_own_units(view, state.unit_limit, &mut own);
        sections.push(SectionStat {
            name: "own_units",
            tokens: estimate_tokens(&own),
        });
        texture.push_str(&own);

        // 4. Visible enemy.
        let mut enemy = String::new();
        self.render_enemy_units(view, &mut enemy);
        sections.push(SectionStat {
            name: "enemy",
            tokens: estimate_tokens(&enemy),
        });
        texture.push_str(&enemy);

        // 5. Economy.
        let mut economy = String::new();
        self.render_economy(view, &mut economy);
        sections.push(SectionStat {
            name: "economy",
            tokens: estimate_tokens(&economy),
        });
        texture.push_str(&economy);

        // 6. Research.
        let mut research = String::new();
        self.render_research(view, &mut research);
        sections.push(SectionStat {
            name: "research",
            tokens: estimate_tokens(&research),
        });
        texture.push_str(&research);

        // 7. Recent events.
        let mut recent = String::new();
        let event_lines = self.render_events(events, state.event_limit, &mut recent);
        sections.push(SectionStat {
            name: "events",
            tokens: estimate_tokens(&recent),
        });
        texture.push_str(&recent);

        // 8. Available actions (the tool schema, §5.2).
        let mut actions = String::new();
        let _ = writeln!(actions, "## Available actions (tool calls, JSON)");
        let _ = writeln!(actions, "{}", prompt_lines());
        sections.push(SectionStat {
            name: "actions",
            tokens: estimate_tokens(&actions),
        });
        texture.push_str(&actions);

        let stats = CompactStats {
            estimated_tokens: 0,
            trims: trims.to_vec(),
            over_budget: false,
            own_units: rendered_units,
            visible_units: view.visible_units.len(),
            event_lines,
            map_cells,
            map_radius: state.radius,
            sections,
        };

        (texture, stats)
    }

    fn render_header(&self, view: &PlayerView, out: &mut String) {
        let phase = ViewPhaseKind::of_view(view);
        let turns_left = view.phase.victory_limit - view.phase.turn_counter;

        let _ = writeln!(
            out,
            "# M.A.X. — turn {} ({}, mode {}), team {}, phase {:?}, victory: {} ({} left)",
            view.phase.turn_counter,
            play_mode_name(view.phase.play_mode),
            if view.phase.play_mode == PlayMode::SimultaneousMoves {
                "RT"
            } else {
                "TB"
            },
            slot_label(view.observer),
            phase,
            victory_name(view.phase.victory_type),
            turns_left.max(0),
        );
    }

    /// Renders the map section; returns the number of rendered cells.
    fn render_map(&self, view: &PlayerView, radius: i16, out: &mut String) -> usize {
        let center = own_centroid(view);
        let (x0, y0, x1, y1) = window(center, radius);

        let _ = writeln!(
            out,
            "## Map ({MAP_WIDTH}x{MAP_HEIGHT}, window x{x0}..{x1} y{y0}..{y1})"
        );
        let _ = writeln!(
            out,
            "legend: surface RLE rows '/', run 'count:hex' (surface byte); res[kind]=x,y=amount (explored only)"
        );

        let mut census: BTreeMap<u8, usize> = BTreeMap::new();
        for byte in &view.map.surface {
            *census.entry(*byte).or_default() += 1;
        }
        let census = census
            .iter()
            .map(|(byte, count)| format!("{byte:x}={count}"))
            .collect::<Vec<_>>()
            .join(" ");
        let _ = writeln!(out, "surface={census}");

        let width = view.map.width.max(0) as usize;
        let height = view.map.height.max(0) as usize;
        let mut cells = 0usize;
        let mut rows = Vec::new();

        for y in y0..=y1 {
            if y < 0 || usize::from(y as u16) >= height {
                continue;
            }

            let mut row = String::new();
            let mut run_byte: Option<u8> = None;
            let mut run_len = 0usize;

            for x in x0..=x1 {
                if x < 0 || usize::from(x as u16) >= width {
                    continue;
                }

                let index = usize::from(y as u16) * width + usize::from(x as u16);
                let Some(byte) = view.map.surface.get(index).copied() else {
                    continue;
                };

                cells += 1;

                match run_byte {
                    Some(current) if current == byte => run_len += 1,
                    Some(current) => {
                        let _ = write!(row, "{run_len}:{current:x} ");
                        run_byte = Some(byte);
                        run_len = 1;
                    }
                    None => {
                        run_byte = Some(byte);
                        run_len = 1;
                    }
                }
            }

            if let Some(current) = run_byte {
                let _ = write!(row, "{run_len}:{current:x}");
            }

            rows.push(row);
        }

        let _ = writeln!(out, "{}", rows.join("/"));

        // Visible resources, grouped by kind, nearest first, capped per kind.
        let mut by_kind: BTreeMap<&'static str, Vec<(i32, Point, u8)>> = BTreeMap::new();

        for resource in &view.map.resources {
            let cell = Point::new(resource.x, resource.y);
            let distance = chebyshev(center, cell);
            by_kind
                .entry(resource_kind_name(resource.kind))
                .or_default()
                .push((distance, cell, resource.amount));
        }

        for (kind, mut cells_of_kind) in by_kind {
            cells_of_kind
                .sort_by_key(|(distance, cell, amount)| (*distance, cell.x, cell.y, *amount));

            let listed = cells_of_kind
                .iter()
                .take(MAX_RESOURCES_PER_KIND)
                .map(|(_, cell, amount)| format!("{},{}={amount}", cell.x, cell.y))
                .collect::<Vec<_>>()
                .join(" ");
            let more = cells_of_kind.len().saturating_sub(MAX_RESOURCES_PER_KIND);

            if more > 0 {
                let _ = writeln!(out, "res[{kind}]={listed} (+{more} farther)");
            } else {
                let _ = writeln!(out, "res[{kind}]={listed}");
            }
        }

        cells
    }

    /// Renders the own units; returns how many were rendered.
    fn render_own_units(&self, view: &PlayerView, limit: usize, out: &mut String) -> usize {
        let _ = writeln!(out, "## Own units ({})", view.own_units.len());
        let _ = writeln!(
            out,
            "u<ID> TYPE @x,y hp=… spd=…/… ammo=… ord=ORDER:STATE to=x,y pathSteps=n cargo=… par=… cplx=… mine=raw/fuel/gold/total build=type:n research=topic"
        );

        let units = nearest_units(view, limit);

        for unit in &units {
            let _ = writeln!(out, "{}", own_unit_line(unit));
        }

        if units.len() < view.own_units.len() {
            let _ = writeln!(
                out,
                "(+{} farther units omitted by the token budget)",
                view.own_units.len() - units.len()
            );
        }

        units.len()
    }

    fn render_enemy_units(&self, view: &PlayerView, out: &mut String) {
        let _ = writeln!(out, "## Visible enemy ({})", view.visible_units.len());
        let _ = writeln!(
            out,
            "e<ID> TYPE team=… @x,y spotted=0|1 hp=… ord=… (fog of war only)"
        );

        for enemy in &view.visible_units {
            let _ = writeln!(out, "{}", enemy_unit_line(enemy));
        }
    }

    fn render_economy(&self, view: &PlayerView, out: &mut String) {
        let economy = &view.economy;

        let _ = writeln!(out, "## Economy");
        let _ = writeln!(
            out,
            "gold={} points={} objects={} upgradeGold={} clan={:?}",
            economy.gold,
            economy.team_points,
            economy.number_of_objects_created,
            economy.stats_gold_spent_on_upgrades,
            economy.team_clan,
        );

        for complex in &economy.complexes {
            let _ = writeln!(
                out,
                "complex {}: raw={} fuel={} gold={} power={} workers={} buildings={}",
                complex.id,
                complex.raw,
                complex.fuel,
                complex.gold,
                complex.power,
                complex.workers,
                complex.buildings,
            );
        }

        // Losses only: `team_unit_counters` is the next production ordinal of each type
        // (it starts at 1 for all 93 types), not a count of live units — printing it
        // would mislead the model, so it stays out of the prompt.
        let losses = non_zero_counters(&economy.casualties);
        if !losses.is_empty() {
            let _ = writeln!(out, "lost: {losses}");
        }
    }

    fn render_research(&self, view: &PlayerView, out: &mut String) {
        let _ = writeln!(out, "## Research (topic level turns alloc)");

        let mut any = false;

        for (index, topic) in view.economy.research.iter().enumerate() {
            if topic.research_level == 0 && topic.allocation == 0 && topic.turns_to_complete == 0 {
                continue;
            }

            any = true;
            let _ = writeln!(
                out,
                "{index}:{} level={} turns={} alloc={}",
                research_topic_name(index),
                topic.research_level,
                topic.turns_remaining(),
                topic.allocation,
            );
        }

        if !any {
            let _ = writeln!(out, "none");
        }
    }

    /// Renders the newest `limit` events; returns how many were rendered.
    fn render_events(&self, events: &[AiVisibleEvent], limit: usize, out: &mut String) -> usize {
        let _ = writeln!(out, "## Recent events (newest last)");

        if limit == 0 || events.is_empty() {
            let _ = writeln!(out, "none");

            return 0;
        }

        let start = events.len().saturating_sub(limit);

        for event in &events[start..] {
            let _ = writeln!(out, "{}", event_line(event));
        }

        events.len() - start
    }
}
