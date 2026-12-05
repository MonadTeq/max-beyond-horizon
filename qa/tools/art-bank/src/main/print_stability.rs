//! The report of `stability`: the per-resource drift tables and the pair list.
//!
//! Split from `main` under HR-2.2; behaviour-neutral.

use super::*;

/// The report of `stability`.
pub(super) fn print_stability(summary: &StabilitySummary) {
    println!("## art-bank stability — frame-to-frame palette drift (AI vs identity)");
    println!();
    println!("| metric | value |");
    println!("|---|---|");
    println!("| input | `{}` |", summary.input.display());

    let references = summary
        .references
        .iter()
        .map(|(scale, path)| format!("x{scale}: `{}`", path.display()))
        .collect::<Vec<_>>()
        .join("<br>");
    println!("| reference | {references} |");
    println!("| factor | {:.2} |", summary.factor);
    println!("| floor | {:.4} |", summary.floor);
    println!();
    println!(
        "metric: total variation of the per-frame painted-index histogram \
         (0 = identical palette mix, 1 = disjoint); allowance: \
         `factor × max(identity pair, identity mean) + floor`."
    );
    println!();

    let mut per_scale: BTreeMap<u32, Vec<&ResourceStability>> = BTreeMap::new();

    for resource in &summary.resources {
        per_scale.entry(resource.scale).or_default().push(resource);
    }

    for (scale, resources) in per_scale {
        println!("### x{scale}");
        println!();
        println!(
            "| resource | frames ref/AI | pairs | identity max | identity mean | AI max | \
             AI mean | max ratio | mean ratio | colour max ref/AI | gate |"
        );
        println!("|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|");

        for resource in &resources {
            println!(
                "| {} | {}/{} | {} | {:.4} | {:.4} | {:.4} | {:.4} | {} | {} | {:.4}/{:.4} | {} |",
                resource.resource,
                resource.frames,
                resource.ai_frames,
                resource.pairs.len(),
                resource.identity_max,
                resource.identity_mean,
                resource.ai_max,
                resource.ai_mean,
                ratio_text(resource.max_ratio),
                ratio_text(resource.mean_ratio),
                resource.identity_color_max,
                resource.ai_color_max,
                if resource.passed() { "pass" } else { "FAIL" }
            );
        }

        println!();
        println!(
            "| resource | distinct indices ref | distinct indices AI | same-frame TV max | \
             same-frame TV mean |"
        );
        println!("|---|---:|---:|---:|---:|");

        for resource in &resources {
            println!(
                "| {} | {}–{} | {}–{} | {:.4} | {:.4} |",
                resource.resource,
                resource.identity_distinct_min,
                resource.identity_distinct_max,
                resource.ai_distinct_min,
                resource.ai_distinct_max,
                resource.same_frame_max,
                resource.same_frame_mean
            );
        }

        println!();
    }

    println!("### Adjacent pairs (worst AI drift first)");
    println!();
    println!("| resource | scale | pair | identity TV | AI TV | allowed | AI/identity | over |");
    println!("|---|---|---|---:|---:|---:|---:|---|");

    let mut rows: Vec<(&ResourceStability, &PairDrift)> = summary
        .resources
        .iter()
        .flat_map(|resource| resource.pairs.iter().map(move |pair| (resource, pair)))
        .collect();
    rows.sort_by(|left, right| right.1.ai.total_cmp(&left.1.ai));

    for (resource, pair) in rows.iter().take(60) {
        println!(
            "| {} | x{} | {}->{} | {:.4} | {:.4} | {:.4} | {} | {} |",
            resource.resource,
            resource.scale,
            pair.previous,
            pair.next,
            pair.identity,
            pair.ai,
            pair.allowed,
            ratio_text(pair_ratio(pair)),
            if pair.over_limit { "yes" } else { "no" }
        );
    }

    if rows.len() > 60 {
        println!();
        println!("- … and {} more pair(s)", rows.len() - 60);
    }

    println!();

    let failures = summary.all_failures();
    let pairs: usize = summary
        .resources
        .iter()
        .map(|resource| resource.pairs.len())
        .sum();
    let over: usize = summary
        .resources
        .iter()
        .map(ResourceStability::over_limit_pairs)
        .sum();

    if failures.is_empty() {
        println!(
            "result: **PASS** — {pairs} adjacent pair(s) within {:.2}x of the identity drift \
             (floor {:.4}), {over} over the allowance",
            summary.factor, summary.floor
        );
    } else {
        println!(
            "result: **FAIL** — {} problem(s), {over} of {pairs} adjacent pair(s) over the \
             allowance",
            failures.len()
        );
        println!();

        for failure in failures.iter().take(40) {
            println!("- {failure}");
        }

        if failures.len() > 40 {
            println!("- … and {} more", failures.len() - 40);
        }
    }
}

/// A ratio as a report cell (`inf` when the baseline is zero).
fn ratio_text(value: f64) -> String {
    if value.is_finite() {
        format!("{value:.2}")
    } else {
        "inf".to_string()
    }
}

/// AI/identity ratio of one pair, with the zero-baseline case spelled out.
fn pair_ratio(pair: &PairDrift) -> f64 {
    if pair.identity > 1e-12 {
        pair.ai / pair.identity
    } else if pair.ai > 1e-12 {
        f64::INFINITY
    } else {
        1.0
    }
}
